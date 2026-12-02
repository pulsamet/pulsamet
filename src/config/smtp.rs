use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Smtp {
    #[env("MAIL_HOST", default = "localhost")]
    pub host: String,

    #[env("MAIL_PORT", default = 587)]
    pub port: u16,

    /// `starttls`, `tls` (implicit TLS, usually port 465) or `none`.
    #[env("MAIL_ENCRYPTION", default = "starttls")]
    pub encryption: String,

    #[env("MAIL_USERNAME", default = "")]
    pub username: String,

    #[env("MAIL_PASSWORD", default = "")]
    pub password: String,
}
