use laravel::mail::{Address, Email, SentMessage, Transport};
use lettre::message::header::{ContentType, HeaderName, HeaderValue};
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

use crate::config::smtp::Smtp;

/// Delivers email through an SMTP relay, since Laravel for Rust ships no SMTP transport.
pub struct SmtpTransport {
    relay: AsyncSmtpTransport<Tokio1Executor>,
}

impl SmtpTransport {
    pub fn new(config: &Smtp) -> laravel::Result<Self> {
        let builder = match config.encryption.as_str() {
            "tls" => AsyncSmtpTransport::<Tokio1Executor>::relay(&config.host).map_err(smtp_error)?,
            "none" => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&config.host),
            "starttls" => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&config.host).map_err(smtp_error)?,
            other => {
                return Err(laravel::Error::msg(format!(
                    "Unknown MAIL_ENCRYPTION {other:?}, expected starttls, tls or none"
                )));
            }
        };

        let mut builder = builder.port(config.port);
        if !config.username.is_empty() {
            builder = builder.credentials(Credentials::new(config.username.clone(), config.password.clone()));
        }

        Ok(Self { relay: builder.build() })
    }
}

impl Transport for SmtpTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        self.relay.send(message(email).await?).await.map_err(smtp_error)?;

        Ok(SentMessage::new(email.id()))
    }
}

async fn message(email: &Email) -> laravel::Result<Message> {
    let mut builder = Message::builder().from(mailbox(email.from())?).subject(email.subject());

    for address in email.reply_to() {
        builder = builder.reply_to(mailbox(address)?);
    }
    for address in email.to() {
        builder = builder.to(mailbox(address)?);
    }
    for address in email.cc() {
        builder = builder.cc(mailbox(address)?);
    }
    for address in email.bcc() {
        builder = builder.bcc(mailbox(address)?);
    }
    for (name, value) in email.headers() {
        let name = HeaderName::new_from_ascii(name.clone()).map_err(smtp_error)?;
        builder = builder.raw_header(HeaderValue::new(name, value.clone()));
    }

    let mut body = MultiPart::mixed().multipart(content(email));
    for attachment in email.attachments() {
        let content_type = ContentType::parse(attachment.mime_type()).map_err(smtp_error)?;
        let bytes = attachment.bytes().await?.to_vec();
        let part = match attachment.content_id() {
            Some(id) => Attachment::new_inline(id.to_owned()).body(bytes, content_type),
            None => Attachment::new(attachment.file_name().to_owned()).body(bytes, content_type),
        };
        body = body.singlepart(part);
    }

    builder.multipart(body).map_err(smtp_error)
}

fn content(email: &Email) -> MultiPart {
    let text = email.text().unwrap_or_default().to_owned();

    match email.html() {
        Some(html) => MultiPart::alternative_plain_html(text, html.to_owned()),
        None => MultiPart::mixed().singlepart(SinglePart::plain(text)),
    }
}

fn mailbox(address: &Address) -> laravel::Result<Mailbox> {
    let email = address.email().parse().map_err(smtp_error)?;

    Ok(Mailbox::new(address.name().map(str::to_owned), email))
}

fn smtp_error(error: impl std::fmt::Display) -> laravel::Error {
    laravel::Error::msg(format!("SMTP delivery failed: {error}"))
}
