//! Deterministic Dependency Resolution Engine with Cycle Detection (P18.8).

use kernel::extension::{ExtensionDependency, ExtensionError, ExtensionId, ExtensionVersion};
use std::collections::{HashMap, HashSet};

/// Declared node for dependency graph resolution.
#[derive(Debug, Clone)]
pub struct DependencyNode {
    pub extension_id: ExtensionId,
    pub version: ExtensionVersion,
    pub dependencies: Vec<ExtensionDependency>,
}

/// Topological dependency resolver.
pub struct DependencyResolver;

impl DependencyResolver {
    /// Resolve a set of extension packages into a deterministic linear load order.
    /// Invariant: Detects cycles and rejects cyclic dependency graphs fail-closed.
    pub fn resolve(nodes: &[DependencyNode]) -> Result<Vec<ExtensionId>, ExtensionError> {
        let node_map: HashMap<ExtensionId, &DependencyNode> =
            nodes.iter().map(|n| (n.extension_id.clone(), n)).collect();

        let mut order = Vec::new();
        let mut visited = HashSet::new();
        let mut visiting = HashSet::new();

        for node in nodes {
            if !visited.contains(&node.extension_id) {
                Self::visit(
                    &node.extension_id,
                    &node_map,
                    &mut visited,
                    &mut visiting,
                    &mut order,
                )?;
            }
        }

        Ok(order)
    }

    fn visit(
        current: &ExtensionId,
        node_map: &HashMap<ExtensionId, &DependencyNode>,
        visited: &mut HashSet<ExtensionId>,
        visiting: &mut HashSet<ExtensionId>,
        order: &mut Vec<ExtensionId>,
    ) -> Result<(), ExtensionError> {
        if visiting.contains(current) {
            return Err(ExtensionError::CyclicDependency(format!(
                "Circular dependency involving '{}'",
                current
            )));
        }

        if !visited.contains(current) {
            visiting.insert(current.clone());

            if let Some(node) = node_map.get(current) {
                for dep in &node.dependencies {
                    if let Some(dep_node) = node_map.get(&dep.extension_id) {
                        if !version_matches_req(&dep.version_req, &dep_node.version).map_err(|e| {
                            ExtensionError::DependencyResolutionFailed(format!(
                                "Invalid version requirement '{}' for dependency '{}' of '{}': {}",
                                dep.version_req, dep.extension_id, current, e
                            ))
                        })? {
                            return Err(ExtensionError::DependencyResolutionFailed(format!(
                                "Dependency '{}' version {} does not satisfy requirement '{}' of '{}'",
                                dep.extension_id, dep_node.version, dep.version_req, current
                            )));
                        }
                        Self::visit(&dep.extension_id, node_map, visited, visiting, order)?;
                    } else if !dep.optional {
                        return Err(ExtensionError::DependencyResolutionFailed(format!(
                            "Missing required dependency '{}' for extension '{}'",
                            dep.extension_id, current
                        )));
                    }
                }
            }

            visiting.remove(current);
            visited.insert(current.clone());
            order.push(current.clone());
        }

        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct VersionParts {
    major: u64,
    minor: u64,
    patch: u64,
}

#[derive(Debug, Clone, Copy)]
struct ReqVersion {
    major: Option<u64>,
    minor: Option<u64>,
    patch: Option<u64>,
}

fn version_parts(version: &ExtensionVersion) -> VersionParts {
    VersionParts {
        major: u64::from(version.major),
        minor: u64::from(version.minor),
        patch: u64::from(version.patch),
    }
}

fn parse_req_version(raw: &str) -> Result<ReqVersion, String> {
    let core = raw
        .trim()
        .split(['-', '+'])
        .next()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("invalid version requirement '{raw}'"))?;
    let mut parsed = [None, None, None];
    let mut count = 0usize;
    for part in core.split('.') {
        if count >= parsed.len() {
            return Err(format!("invalid version requirement '{raw}'"));
        }
        let part = part.trim();
        if part.is_empty() {
            return Err(format!("invalid version requirement '{raw}'"));
        }
        parsed[count] = if part == "*" || part.eq_ignore_ascii_case("x") {
            None
        } else {
            Some(
                part.parse::<u64>()
                    .map_err(|_| format!("invalid version requirement '{raw}'"))?,
            )
        };
        count += 1;
    }
    if count == 0 || parsed[0].is_none() {
        return Err(format!("invalid version requirement '{raw}'"));
    }
    Ok(ReqVersion {
        major: parsed[0],
        minor: parsed[1],
        patch: parsed[2],
    })
}

fn version_matches_req(req: &str, version: &ExtensionVersion) -> Result<bool, String> {
    let mut rest = req.trim();
    if rest.is_empty() {
        return Err("empty version requirement".into());
    }
    let v = version_parts(version);
    let mut clauses = 0usize;
    while !rest.is_empty() {
        rest = rest.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
        if rest.is_empty() {
            break;
        }
        let op = if let Some(value) = rest.strip_prefix(">=") {
            rest = value;
            ">="
        } else if let Some(value) = rest.strip_prefix("<=") {
            rest = value;
            "<="
        } else if let Some(value) = rest.strip_prefix('>') {
            rest = value;
            ">"
        } else if let Some(value) = rest.strip_prefix('<') {
            rest = value;
            "<"
        } else if let Some(value) = rest.strip_prefix('=') {
            rest = value;
            "="
        } else if let Some(value) = rest.strip_prefix('^') {
            rest = value;
            "^"
        } else if let Some(value) = rest.strip_prefix('~') {
            rest = value;
            "~"
        } else {
            ""
        };
        rest = rest.trim_start();
        let end = rest
            .find(|c: char| c == ',' || c.is_whitespace())
            .unwrap_or(rest.len());
        let raw_version = &rest[..end];
        rest = &rest[end..];
        if raw_version.is_empty() {
            return Err(format!("invalid version requirement '{req}'"));
        }
        if !matches_clause(op, raw_version, v)? {
            return Ok(false);
        }
        clauses += 1;
    }
    if clauses == 0 {
        return Err("empty version requirement".into());
    }
    Ok(true)
}

fn matches_clause(op: &str, raw: &str, v: VersionParts) -> Result<bool, String> {
    if raw.trim() == "*" || raw.trim().eq_ignore_ascii_case("x") {
        return Ok(true);
    }
    let r = parse_req_version(raw)?;
    let base = VersionParts {
        major: r.major.unwrap_or(0),
        minor: r.minor.unwrap_or(0),
        patch: r.patch.unwrap_or(0),
    };
    match op {
        "=" => {
            if let Some(major) = r.major {
                if v.major != major {
                    return Ok(false);
                }
            }
            if let Some(minor) = r.minor {
                if v.minor != minor {
                    return Ok(false);
                }
            }
            if let Some(patch) = r.patch {
                if v.patch != patch {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        ">=" => Ok(v >= base),
        ">" => Ok(v > base),
        "<=" => Ok(v <= base),
        "<" => Ok(v < base),
        "^" | "" => {
            if v < base {
                return Ok(false);
            }
            let Some(major) = r.major else {
                return Ok(true);
            };
            let upper = if major > 0 {
                VersionParts {
                    major: major.saturating_add(1),
                    minor: 0,
                    patch: 0,
                }
            } else if let Some(minor) = r.minor {
                if minor > 0 {
                    VersionParts {
                        major: 0,
                        minor: minor.saturating_add(1),
                        patch: 0,
                    }
                } else {
                    VersionParts {
                        major: 0,
                        minor: 0,
                        patch: r.patch.unwrap_or(0).saturating_add(1),
                    }
                }
            } else {
                VersionParts {
                    major: 1,
                    minor: 0,
                    patch: 0,
                }
            };
            Ok(v < upper)
        }
        "~" => {
            if v < base {
                return Ok(false);
            }
            let Some(major) = r.major else {
                return Ok(true);
            };
            let upper = if let Some(minor) = r.minor {
                VersionParts {
                    major,
                    minor: minor.saturating_add(1),
                    patch: 0,
                }
            } else {
                VersionParts {
                    major: major.saturating_add(1),
                    minor: 0,
                    patch: 0,
                }
            };
            Ok(v < upper)
        }
        _ => Err(format!("unsupported version operator '{op}'")),
    }
}
