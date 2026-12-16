use crate::{MailOptions, MailReceipt, NativeMailerError, SendTemplateMail};
use lettre::{
    AsyncSmtpTransport, Message, Tokio1Executor,
    message::{Mailbox, MultiPart, SinglePart},
};
use minijinja::{AutoEscape, Environment};
use nest_core::Injectable;
use std::sync::Arc;

#[derive(Debug, thiserror::Error)]
pub enum MailError {
    #[error("provide at least one recipient and one message body")]
    InvalidMessage,
    #[error(transparent)]
    Build(#[from] lettre::error::Error),
    #[error(transparent)]
    Smtp(#[from] lettre::transport::smtp::Error),
    #[error(transparent)]
    Template(#[from] minijinja::Error),
}

pub struct SendMail {
    pub to: Vec<Mailbox>,
    pub subject: String,
    pub text: Option<String>,
    pub html: Option<String>,
}

pub struct MailService {
    options: Arc<MailOptions>,
}

impl MailService {
    pub fn new(from: Mailbox, transport: AsyncSmtpTransport<Tokio1Executor>) -> Self {
        Self::from_options(Arc::new(MailOptions {
            from,
            transport: Arc::new(transport),
            templates: Default::default(),
        }))
    }

    pub fn render_html(
        &self,
        template: &str,
        values: impl serde::Serialize,
    ) -> Result<String, MailError> {
        let mut environment = Environment::new();
        environment.set_auto_escape_callback(|_| AutoEscape::Html);
        Ok(environment.render_str(template, values)?)
    }

    pub async fn send(&self, mail: SendMail) -> Result<(), MailError> {
        match self.deliver(None, mail).await {
            Ok(_) => Ok(()),
            Err(NativeMailerError::Legacy(error)) => Err(error),
            // Legacy callers keep their closed error type. Native transport
            // details are available from send_mail/sendMail.
            Err(_) => Err(MailError::InvalidMessage),
        }
    }

    #[allow(non_snake_case)]
    pub async fn sendMail<T: serde::Serialize>(
        &self,
        mail: SendTemplateMail<T>,
    ) -> Result<MailReceipt, NativeMailerError> {
        self.send_mail(mail).await
    }

    pub async fn send_mail<T: serde::Serialize>(
        &self,
        mail: SendTemplateMail<T>,
    ) -> Result<MailReceipt, NativeMailerError> {
        let html = self
            .options
            .templates
            .render(&mail.template, &mail.context)?;
        self.deliver(
            mail.from,
            SendMail {
                to: mail.to,
                subject: mail.subject,
                text: mail.text,
                html: Some(html),
            },
        )
        .await
    }

    async fn deliver(
        &self,
        from: Option<Mailbox>,
        mail: SendMail,
    ) -> Result<MailReceipt, NativeMailerError> {
        if mail.to.is_empty() {
            return Err(MailError::InvalidMessage.into());
        }
        let mut message = Message::builder()
            .from(from.unwrap_or_else(|| self.options.from.clone()))
            .subject(mail.subject);
        for recipient in mail.to {
            message = message.to(recipient);
        }
        let message = match (mail.text, mail.html) {
            (Some(text), Some(html)) => {
                message.multipart(MultiPart::alternative_plain_html(text, html))
            }
            (Some(text), None) => message.singlepart(SinglePart::plain(text)),
            (None, Some(html)) => message.singlepart(SinglePart::html(html)),
            (None, None) => return Err(MailError::InvalidMessage.into()),
        }
        .map_err(MailError::from)?;
        self.options.transport.deliver(message).await
    }
}

#[Injectable]
impl MailService {
    #[inject]
    fn from_options(options: Arc<MailOptions>) -> Self {
        Self { options }
    }
}
