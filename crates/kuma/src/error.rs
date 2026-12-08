/// Erreurs d'analyse d'une sauvegarde. Aucun message n'embarque de contenu du fichier analysé.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("Le fichier fait {size} octets, au-delà de la limite de {max} octets")]
    TooLarge { size: u64, max: u64 },

    #[error("La sauvegarde contient {count} moniteurs, au-delà de la limite de {max}")]
    TooManyMonitors { count: usize, max: usize },

    #[error("Format non reconnu : une sauvegarde JSON ou une base SQLite d'Uptime Kuma est attendue")]
    UnknownFormat,

    #[error("Le fichier n'est pas une base SQLite")]
    NotSqlite,

    #[error("JSON invalide : {0}")]
    InvalidJson(String),

    #[error("Structure de sauvegarde invalide : {0}")]
    InvalidStructure(String),

    #[error("Table « {0} » absente de la base Uptime Kuma")]
    MissingTable(&'static str),

    #[error("Lecture du fichier impossible : {0}")]
    Io(#[from] std::io::Error),

    #[error("Lecture de la base impossible : {0}")]
    Database(#[from] sqlx::Error),
}
