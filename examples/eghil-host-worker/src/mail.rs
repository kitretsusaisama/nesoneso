//! Worker mail failover chain and mail.send job handler.

use eghil_foundation::{codes, AppError, ErrorCategory, Retryability, Severity};
use eghil_jobs::{BoxFuture, DurableJob, JobHandler};
use eghil_notifications::{Mailable, ResolvedMailAttachment, DEFAULT_MAX_ATTACHMENT_BYTES};
use eghil_storage::StoragePort;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

pub const MAIL_SEND_JOB: &str = "mail.send";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportKind {
    Log,
    Smtp,
}

#[derive(Debug, Clone)]
pub struct MailerSpec {
    pub name: String,
    pub transport: TransportKind,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub from: String,
    pub timeout_ms: u64,
}

impl MailerSpec {
    fn healthy(&self) -> bool {
        match self.transport {
            TransportKind::Log => true,
            TransportKind::Smtp => !self.host.is_empty(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedMail {
    pub to: Vec<String>,
    pub subject: String,
    pub text: Option<String>,
}

#[derive(Debug, Default)]
pub struct SmtpSandbox {
    pub mailables: Mutex<Vec<RecordedMail>>,
}

impl SmtpSandbox {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn send_mailable(
        &self,
        mail: &Mailable,
        _attachments: &[ResolvedMailAttachment],
    ) -> Result<(), AppError> {
        let recorded = RecordedMail {
            to: mail.to.clone(),
            subject: mail.subject.clone(),
            text: mail.text.clone(),
        };
        self.mailables.lock().unwrap().push(recorded);
        Ok(())
    }
}

enum BuiltMailer {
    Log(SmtpSandbox),
    Smtp,
}

struct ChainEntry {
    spec: MailerSpec,
    mailer: BuiltMailer,
}

pub struct MailChain {
    chain: Vec<String>,
    entries: BTreeMap<String, ChainEntry>,
}

impl std::fmt::Debug for MailChain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailChain")
            .field("chain", &self.chain)
            .finish_non_exhaustive()
    }
}

impl MailChain {
    pub fn new(chain: &str, specs: Vec<MailerSpec>) -> Result<Self, AppError> {
        let names: Vec<String> = chain
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if names.is_empty() {
            return Err(AppError::validation(
                "mail: mail.default is empty (set it to a comma-separated mailer list)",
            ));
        }
        let mut declared: BTreeMap<String, MailerSpec> = BTreeMap::new();
        for spec in specs {
            declared.insert(spec.name.clone(), spec);
        }

        let mut entries: BTreeMap<String, ChainEntry> = BTreeMap::new();
        for name in &names {
            if entries.contains_key(name) {
                return Err(AppError::validation(format!(
                    "mail: mail.default repeats mailer {name:?}"
                )));
            }
            let spec = match declared.get(name) {
                Some(spec) => spec.clone(),
                None if name == "log" => MailChain::builtin_log(name),
                None => {
                    let mut known: Vec<&str> =
                        declared.keys().map(|s| s.as_str()).collect::<Vec<_>>();
                    known.push("log");
                    known.sort_unstable();
                    return Err(AppError::validation(format!(
                        "mail: unknown mailer {name:?} in mail.default (known: {})",
                        known.join(", ")
                    )));
                }
            };
            if spec.transport == TransportKind::Smtp && spec.host.is_empty() {
                return Err(AppError::validation(format!(
                    "mail: mailer {name:?} is smtp but has no host"
                )));
            }
            let mailer = match spec.transport {
                TransportKind::Log => BuiltMailer::Log(SmtpSandbox::new()),
                TransportKind::Smtp => BuiltMailer::Smtp,
            };
            entries.insert(name.clone(), ChainEntry { spec, mailer });
        }
        Ok(Self {
            chain: names,
            entries,
        })
    }

    fn builtin_log(name: &str) -> MailerSpec {
        MailerSpec {
            name: name.to_string(),
            transport: TransportKind::Log,
            host: String::new(),
            port: 0,
            username: String::new(),
            password: String::new(),
            from: String::new(),
            timeout_ms: 1000,
        }
    }

    pub fn names(&self) -> Vec<&str> {
        self.chain.iter().map(|s| s.as_str()).collect()
    }

    pub fn select(&self) -> Result<&str, AppError> {
        let mut unhealthy = Vec::new();
        for name in &self.chain {
            if self.entries[name.as_str()].spec.healthy() {
                return Ok(name.as_str());
            }
            unhealthy.push(name.clone());
        }
        Err(AppError::new(
            codes::EXTERNAL,
            ErrorCategory::External,
            Severity::Medium,
            Retryability::Retryable,
            format!("all chain mailers unhealthy: {}", unhealthy.join(", ")),
        ))
    }

    pub fn send_mailable(
        &self,
        mail: &Mailable,
        attachments: &[ResolvedMailAttachment],
    ) -> Result<(), AppError> {
        // Validate BEFORE selecting a mailer or touching a transport. An empty
        // recipient list or an address with no `@` is a caller error, not a
        // delivery failure: handing it to the chain would burn an unhealthy
        // failover hop (and, once SMTP is live, an actual SMTP attempt) on a
        // message that could never be delivered. The `send` path above already
        // validates for exactly this reason; `send_mailable` is the richer
        // entry point and must not be the weaker one.
        mail.validate()?;
        let name = self.select()?;
        match &self.entries[name].mailer {
            BuiltMailer::Log(sandbox) => sandbox.send_mailable(mail, attachments),
            BuiltMailer::Smtp => Err(AppError::persistence("SMTP live delivery not connected")),
        }
    }
}

pub struct MailSendHandler {
    chain: MailChain,
    storage: Option<Arc<dyn StoragePort>>,
}

impl MailSendHandler {
    pub fn new(chain: MailChain, storage: Option<Arc<dyn StoragePort>>) -> Self {
        Self { chain, storage }
    }
}

impl JobHandler for MailSendHandler {
    fn name(&self) -> &str {
        MAIL_SEND_JOB
    }

    fn handle<'a>(&'a self, job: &'a DurableJob) -> BoxFuture<'a, Result<(), AppError>> {
        Box::pin(async move {
            let mail: Mailable = serde_json::from_value(job.payload.clone()).map_err(|error| {
                AppError::validation(format!("mail.send payload is not a valid Mailable: {error}"))
            })?;
            mail.validate()?;
            let attachments = match &self.storage {
                Some(storage) => {
                    mail.resolve_attachments(storage.as_ref(), DEFAULT_MAX_ATTACHMENT_BYTES)?
                }
                None if mail.attachments.is_empty() => Vec::new(),
                None => {
                    return Err(AppError::validation(
                        "mail.send attachment resolution requires a configured storage disk",
                    ));
                }
            };
            self.chain.send_mailable(&mail, &attachments)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eghil_jobs::{build_from_def, JobDef};
    use eghil_notifications::MailAttachment;
    use eghil_storage::ObjectRef;
    use time::OffsetDateTime;

    fn sample_mail() -> Mailable {
        Mailable {
            to: vec!["patient@example.test".into()],
            cc: vec![],
            bcc: vec![],
            from: None,
            reply_to: None,
            subject: "Appointment reminder".into(),
            text: Some("Your appointment is booked.".into()),
            html: None,
            headers: vec![],
            attachments: vec![],
        }
    }

    fn job_for(mail: &Mailable) -> DurableJob {
        build_from_def(
            &JobDef::new(MAIL_SEND_JOB),
            serde_json::to_value(mail).expect("mail serializes"),
            OffsetDateTime::now_utc(),
        )
    }

    #[tokio::test]
    async fn mail_send_handler_delivers_the_deserialized_mailable_through_the_chain() {
        let chain = MailChain::new("log", vec![]).expect("built-in log chain");
        let handler = MailSendHandler::new(chain, None);
        let mail = sample_mail();
        let job = job_for(&mail);

        handler.handle(&job).await.expect("the mailable delivers");

        let recorded = match &handler.chain.entries["log"].mailer {
            BuiltMailer::Log(sandbox) => sandbox.mailables.lock().unwrap().clone(),
            BuiltMailer::Smtp => panic!("the built-in log mailer must stay a log transport"),
        };
        assert_eq!(recorded.len(), 1, "the chain recorded exactly one delivery");
        assert_eq!(recorded[0].subject, mail.subject);
        assert_eq!(recorded[0].to, mail.to);
        assert_eq!(recorded[0].text, mail.text);
    }

    #[tokio::test]
    async fn mail_send_handler_refuses_malformed_payloads_and_invalid_mailables() {
        let chain = MailChain::new("log", vec![]).expect("built-in log chain");
        let handler = MailSendHandler::new(chain, None);

        let malformed = build_from_def(
            &JobDef::new(MAIL_SEND_JOB),
            serde_json::json!({ "not": "a mailable" }),
            OffsetDateTime::now_utc(),
        );
        let error = handler
            .handle(&malformed)
            .await
            .expect_err("missing fields are refused");
        assert!(error.public_message.contains("payload"), "{}", error.public_message);

        let mut invalid = sample_mail();
        invalid.to.clear();
        let error = handler
            .handle(&job_for(&invalid))
            .await
            .expect_err("a recipientless mailable is refused");
        assert!(error.public_message.contains("recipient"), "{}", error.public_message);
    }

    #[tokio::test]
    async fn mail_send_handler_resolves_storage_attachments_and_refuses_missing_bytes() {
        let root = std::env::temp_dir().join(format!(
            "eghil-worker-mail-handler-{}",
            uuid::Uuid::now_v7()
        ));
        let disk = Arc::new(
            crate::local_disk::LocalDisk::new(root.clone()).expect("local disk is created"),
        );
        let object = disk
            .put("uploads", "note.txt", b"attachment bytes".to_vec())
            .expect("attachment object is stored");
        let storage: Arc<dyn StoragePort> = disk.clone();
        let chain = MailChain::new("log", vec![]).expect("built-in log chain");
        let handler = MailSendHandler::new(chain, Some(storage));

        let mut mail = sample_mail();
        mail.attachments.push(MailAttachment {
            filename: "note.txt".into(),
            content_type: "text/plain".into(),
            object: object.clone(),
        });
        handler
            .handle(&job_for(&mail))
            .await
            .expect("stored attachment resolves and sends");

        mail.attachments[0].object = ObjectRef {
            bucket: "uploads".into(),
            key: "missing.txt".into(),
        };
        let error = handler
            .handle(&job_for(&mail))
            .await
            .expect_err("a missing attachment fails the attempt");
        assert!(error.public_message.contains("missing.txt"), "{}", error.public_message);

        let no_storage = MailSendHandler::new(
            MailChain::new("log", vec![]).expect("built-in log chain"),
            None,
        );
        let error = no_storage
            .handle(&job_for(&mail))
            .await
            .expect_err("attachments without a storage port are refused");
        assert!(error.public_message.contains("storage"), "{}", error.public_message);

        std::fs::remove_dir_all(&root).ok();
    }
}
