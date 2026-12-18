//! Данные: вход и запросы к Google, файлы на диске, общий бот. Только сеть и диск — никакой логики экранов.
pub mod api;
pub mod d1;
mod import;
pub mod bot;
pub mod google;
pub mod scopes;
pub mod store;
pub mod session;
