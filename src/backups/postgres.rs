use std::path::Path;

use laravel::process::Process;
use laravel::time::ToSpan;

/// Tables techniques laissées hors des sauvegardes : la restauration ne les touche pas, si bien que
/// les sessions, la file de travaux et les réglages de sauvegarde survivent à une restauration.
/// `--exclude-table` garde la séquence d'une table exclue, que `pg_restore --clean` ne peut pas
/// supprimer tant que la table l'utilise : elle est exclue à part.
const SKIPPED_TABLES: [&str; 9] = [
    "sessions",
    "cache",
    "cache_locks",
    "jobs",
    "job_batches",
    "job_batch_jobs",
    "failed_jobs",
    "process_usages",
    "backup_settings",
];

pub async fn dump(database_url: &str, file: &Path) -> laravel::Result<()> {
    let connection = Connection::parse(database_url);
    let mut command = vec![
        "pg_dump".to_owned(),
        "--format=custom".to_owned(),
        "--no-owner".to_owned(),
        "--no-privileges".to_owned(),
        format!("--file={}", file.display()),
    ];
    for table in SKIPPED_TABLES {
        command.push(format!("--exclude-table={table}"));
        command.push(format!("--exclude-table={table}_id_seq"));
    }
    command.push(format!("--dbname={}", connection.url));

    run(command, connection.password).await
}

pub async fn restore(database_url: &str, file: &Path) -> laravel::Result<()> {
    let connection = Connection::parse(database_url);
    let command = vec![
        "pg_restore".to_owned(),
        "--clean".to_owned(),
        "--if-exists".to_owned(),
        "--no-owner".to_owned(),
        "--no-privileges".to_owned(),
        "--single-transaction".to_owned(),
        format!("--dbname={}", connection.url),
        file.display().to_string(),
    ];

    run(command, connection.password).await
}

/// Le mot de passe passe par `PGPASSWORD` : la ligne de commande finit dans les messages d'erreur.
async fn run(command: Vec<String>, password: Option<String>) -> laravel::Result<()> {
    let program = command[0].clone();
    let mut process = Process::new(command).timeout(1.hours());
    if let Some(password) = password {
        process = process.env("PGPASSWORD", password);
    }

    let result = match process.run().await {
        Ok(result) => result,
        Err(error)
            if error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) =>
        {
            return Err(laravel::Error::msg(format!(
                "{program} est introuvable sur ce serveur. Installez le client PostgreSQL 18 (l'image Docker de Pulsamet l'inclut)."
            )));
        }
        Err(error) => return Err(error),
    };
    if result.failed() {
        return Err(laravel::Error::msg(format!(
            "{program} a échoué : {}",
            result.error_output().trim()
        )));
    }

    Ok(())
}

struct Connection {
    url: String,
    password: Option<String>,
}

impl Connection {
    fn parse(database_url: &str) -> Self {
        let unchanged = || Self {
            url: database_url.to_owned(),
            password: None,
        };
        let Some((scheme, rest)) = database_url.split_once("://") else {
            return unchanged();
        };
        let (authority, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
        let Some((user_info, host)) = authority.rsplit_once('@') else {
            return unchanged();
        };
        let Some((user, password)) = user_info.split_once(':') else {
            return unchanged();
        };

        Self {
            url: format!("{scheme}://{user}@{host}{path}"),
            password: Some(percent_decode(password)),
        }
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = (bytes[index] == b'%')
            .then(|| text.get(index + 1..index + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                decoded.push(byte);
                index += 3;
            }
            None => {
                decoded.push(bytes[index]);
                index += 1;
            }
        }
    }

    String::from_utf8_lossy(&decoded).into_owned()
}
