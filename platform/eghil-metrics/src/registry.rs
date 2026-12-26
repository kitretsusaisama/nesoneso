//! Metrics registry (Sentinel S5 §21/§22): counters/gauges/histograms with
//! bounded label cardinality (overflow collapses to a hashed bucket, never
//! unbounded unique series).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

/// Fixed latency histogram buckets in milliseconds.
pub const DEFAULT_BUCKETS_MS: &[f64] = &[
    1.0, 5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 1000.0, 2500.0, 5000.0, 10000.0,
];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MetricKey {
    pub name: String,
    pub labels: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct HistogramState {
    pub buckets: Vec<(f64, u64)>, // cumulative counts per upper bound
    pub sum: f64,
    pub count: u64,
}

#[derive(Debug, Clone)]
pub struct MetricsSnapshot {
    pub counters: Vec<(MetricKey, f64)>,
    pub gauges: Vec<(MetricKey, f64)>,
    pub histograms: Vec<(String, HistogramState)>,
}

pub struct MetricsRegistry {
    counters: Mutex<BTreeMap<MetricKey, f64>>,
    gauges: Mutex<BTreeMap<MetricKey, f64>>,
    histograms: Mutex<BTreeMap<String, HistogramState>>,
    bound_ms: Vec<f64>,
    /// Known label-set signatures, bounded by `max_label_sets`; unseen sets
    /// past the cap collapse into one overflow bucket.
    label_sets: Mutex<BTreeSet<String>>,
    max_label_sets: u64,
}

impl MetricsRegistry {
    pub fn new(max_label_sets: u64) -> Self {
        Self {
            counters: Mutex::new(BTreeMap::new()),
            gauges: Mutex::new(BTreeMap::new()),
            histograms: Mutex::new(BTreeMap::new()),
            bound_ms: DEFAULT_BUCKETS_MS.to_vec(),
            label_sets: Mutex::new(BTreeSet::new()),
            max_label_sets,
        }
    }

    fn bound_labels(&self, labels: BTreeMap<String, String>) -> BTreeMap<String, String> {
        let signature: String = labels
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(";");
        let mut known = self.label_sets.lock().expect("label sets poisoned");
        if known.contains(&signature) {
            return labels;
        }
        if known.len() as u64 >= self.max_label_sets {
            // Cardinality overflow (§22): collapse all unseen label sets into
            // ONE overflow bucket so total series stay bounded.
            let mut collapsed = BTreeMap::new();
            collapsed.insert("__overflow__".into(), "collapsed".into());
            return collapsed;
        }
        known.insert(signature);
        labels
    }

    pub fn inc(&self, name: &str, labels: BTreeMap<String, String>, by: f64) {
        let key = MetricKey {
            name: name.into(),
            labels: self.bound_labels(labels),
        };
        self.counters
            .lock()
            .expect("counters poisoned")
            .entry(key)
            .and_modify(|v| *v += by)
            .or_insert(by);
    }

    pub fn set_gauge(&self, name: &str, labels: BTreeMap<String, String>, value: f64) {
        let key = MetricKey {
            name: name.into(),
            labels: self.bound_labels(labels),
        };
        self.gauges
            .lock()
            .expect("gauges poisoned")
            .insert(key, value);
    }

    pub fn observe_ms(&self, name: &str, value_ms: f64) {
        let mut guard = self.histograms.lock().expect("histograms poisoned");
        let state = guard
            .entry(name.to_string())
            .or_insert_with(|| HistogramState {
                buckets: self.bound_ms.iter().map(|b| (*b, 0)).collect(),
                sum: 0.0,
                count: 0,
            });
        state.sum += value_ms;
        state.count += 1;
        for (bound, count) in state.buckets.iter_mut() {
            if value_ms <= *bound {
                *count += 1;
            }
        }
    }

    pub fn snapshot(&self) -> MetricsSnapshot {
        MetricsSnapshot {
            counters: self
                .counters
                .lock()
                .expect("counters poisoned")
                .iter()
                .map(|(k, v)| (k.clone(), *v))
                .collect(),
            gauges: self
                .gauges
                .lock()
                .expect("gauges poisoned")
                .iter()
                .map(|(k, v)| (k.clone(), *v))
                .collect(),
            histograms: self
                .histograms
                .lock()
                .expect("histograms poisoned")
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counter_accumulates_per_label_set() {
        let r = MetricsRegistry::new(100);
        let mut l = BTreeMap::new();
        l.insert("route".into(), "/a".into());
        r.inc("requests", l.clone(), 1.0);
        r.inc("requests", l.clone(), 2.0);
        let s = r.snapshot();
        assert_eq!(s.counters.len(), 1);
        assert!((s.counters[0].1 - 3.0).abs() < 1e-9);
    }

    #[test]
    fn histogram_counts_buckets() {
        let r = MetricsRegistry::new(100);
        r.observe_ms("latency", 3.0);
        r.observe_ms("latency", 300.0);
        let s = r.snapshot();
        let (_, h) = &s.histograms[0];
        assert_eq!(h.count, 2);
        let under_5 = h.buckets.iter().find(|(b, _)| *b == 5.0).unwrap().1;
        let under_500 = h.buckets.iter().find(|(b, _)| *b == 500.0).unwrap().1;
        assert_eq!(under_5, 1);
        assert_eq!(under_500, 2);
    }

    #[test]
    fn cardinality_overflow_collapses_to_hash() {
        let r = MetricsRegistry::new(2);
        for i in 0..10 {
            let mut l = BTreeMap::new();
            l.insert("user".into(), format!("u{i}"));
            r.inc("hits", l, 1.0);
        }
        let s = r.snapshot();
        // At most 2 real series + overflow bucket(s).
        let overflowed = s
            .counters
            .iter()
            .filter(|(k, _)| k.labels.contains_key("__overflow__"))
            .count();
        assert!(
            overflowed >= 1,
            "expected overflow collapse, got {:?}",
            s.counters.len()
        );
        assert!(s.counters.len() <= 4);
    }

    #[test]
    fn known_label_sets_are_recognized_at_cap_and_only_new_ones_overflow() {
        let r = MetricsRegistry::new(2);
        let label = |v: &str| {
            let mut l = BTreeMap::new();
            l.insert("user".to_string(), v.to_string());
            l
        };
        r.inc("hits", label("u0"), 1.0);
        r.inc("hits", label("u1"), 1.0);
        r.inc("hits", label("u0"), 1.0);
        r.inc("hits", label("u2"), 1.0);
        let s = r.snapshot();
        let value = |user: &str| {
            s.counters
                .iter()
                .find(|(k, _)| k.labels.get("user").map(String::as_str) == Some(user))
                .map(|(_, v)| *v)
        };
        assert_eq!(value("u0"), Some(2.0), "existing set stays real at cap");
        assert_eq!(value("u1"), Some(1.0));
        assert_eq!(
            s.counters
                .iter()
                .find(|(k, _)| k.labels.contains_key("__overflow__"))
                .map(|(_, v)| *v),
            Some(1.0),
            "only a genuinely new set past the cap overflows"
        );
        assert_eq!(s.counters.len(), 3);
    }
}
