use crate::{AsyncSmtpTransport, MailError, Mailbox, Tokio1Executor};
use handlebars::Handlebars;
use lettre::{AsyncTransport, Message};
use std::{future::Future, pin::Pin, sync::Arc};

/// A deliberately small transport contract: no connection is made until send.
pub trait MailTransport: Send + Sync + 'static {
    fn deliver(
        &self,
        message: Message,
    ) -> Pin<Box<dyn Future<Output = Result<MailReceipt, NativeMailerError>> + Send + '_>>;
}

#[derive(Debug, thiserror::Error)]
pub enum NativeMailerError {
    #[error(transparent)]
    Legacy(#[from] MailError),
    #[error(transparent)]
    NamedTemplate(#[from] handlebars::TemplateError),
    #[error(transparent)]
    NamedRender(#[from] handlebars::RenderError),
    #[error("mail transport rejected the message")]
    Transport,
}

#[derive(Debug)]
pub enum MailReceipt {
    /// The SMTP relay accepted the transaction; this does not imply inbox delivery.
    SmtpAccepted,
    /// The complete formatted message, retained by the caller only, never transmitted.
    Json(serde_json::Value),
}

impl MailTransport for AsyncSmtpTransport<Tokio1Executor> {
    fn deliver(
        &self,
        message: Message,
    ) -> Pin<Box<dyn Future<Output = Result<MailReceipt, NativeMailerError>> + Send + '_>> {
        Box::pin(async move {
            self.send(message).await.map_err(MailError::from)?;
            Ok(MailReceipt::SmtpAccepted)
        })
    }
}

/// Explicit, deterministic, no-network transport for local development/tests.
#[derive(Default)]
pub struct JsonTransport;

impl MailTransport for JsonTransport {
    fn deliver(
        &self,
        message: Message,
    ) -> Pin<Box<dyn Future<Output = Result<MailReceipt, NativeMailerError>> + Send + '_>> {
        Box::pin(async move {
            Ok(MailReceipt::Json(serde_json::json!({
                "envelope": {
                    "from": message.envelope().from().map(ToString::to_string),
                    "to": message.envelope().to().iter().map(ToString::to_string).collect::<Vec<_>>(),
                },
                "mime": message.formatted(),
            })))
        })
    }
}

/// Register trusted templates by name. Rendered variables are HTML-escaped by default.
pub struct MailTemplates {
    engine: Handlebars<'static>,
}

impl Default for MailTemplates {
    fn default() -> Self {
        let mut engine = Handlebars::new();
        engine.set_strict_mode(true);
        Self { engine }
    }
}

impl MailTemplates {
    pub fn register_template(&mut self, name: &str, source: &str) -> Result<(), NativeMailerError> {
        self.engine.register_template_string(name, source)?;
        Ok(())
    }

    pub fn register_partial(&mut self, name: &str, source: &str) -> Result<(), NativeMailerError> {
        self.engine.register_partial(name, source)?;
        Ok(())
    }

    pub fn render(
        &self,
        name: &str,
        context: &impl serde::Serialize,
    ) -> Result<String, NativeMailerError> {
        Ok(self.engine.render(name, context)?)
    }
}

pub struct MailOptions {
    pub from: Mailbox,
    pub transport: Arc<dyn MailTransport>,
    pub templates: MailTemplates,
}

pub struct SendTemplateMail<T> {
    pub from: Option<Mailbox>,
    pub to: Vec<Mailbox>,
    pub subject: String,
    pub text: Option<String>,
    pub template: String,
    pub context: T,
}
