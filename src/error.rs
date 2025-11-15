// create error enum for quote service
#[derive(Debug, thiserror::Error)]
pub enum QuoteServiceError {
    #[error("Invalid quote type")]
    InvalidQuoteType,
    #[error("One of the following tokens is not compatible with the quote service: {0}, {1}")]
    InvalidTokens(String, String),
    #[error("No paths found between {0} and {1}")]
    PathsNotFound(String, String),
}
