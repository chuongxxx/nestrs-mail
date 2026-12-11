use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, MultiPart, SinglePart},
};
use minijinja::{AutoEscape, Environment};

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
    from: Mailbox,
    transport: AsyncSmtpTransport<Tokio1Executor>,
}

impl MailService {
    pub fn new(from: Mailbox, transport: AsyncSmtpTransport<Tokio1Executor>) -> Self {
        Self { from, transport }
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
        if mail.to.is_empty() {
            return Err(MailError::InvalidMessage);
        }
        let mut message = Message::builder()
            .from(self.from.clone())
            .subject(mail.subject);
        for recipient in mail.to {
            message = message.to(recipient);
        }
        let message = match (mail.text, mail.html) {
            (Some(text), Some(html)) => {
                message.multipart(MultiPart::alternative_plain_html(text, html))?
            }
            (Some(text), None) => message.singlepart(SinglePart::plain(text))?,
            (None, Some(html)) => message.singlepart(SinglePart::html(html))?,
            (None, None) => return Err(MailError::InvalidMessage),
        };
        self.transport.send(message).await?;
        Ok(())
    }
}
