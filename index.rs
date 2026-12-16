#[path = "mail.module.rs"]
mod mail_module;
#[path = "mail.service.rs"]
mod mail_service;
pub use lettre::{AsyncSmtpTransport, Tokio1Executor, message::Mailbox};
pub use mail_module::MailModule;
pub use mail_service::{MailError, MailService, SendMail};

mod native;
pub use native::{
    JsonTransport, MailOptions, MailReceipt, MailTemplates, MailTransport, NativeMailerError,
    SendTemplateMail,
};
