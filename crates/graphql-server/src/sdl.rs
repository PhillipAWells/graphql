//! Schema export for code generation.

use async_graphql::{ObjectType, SDLExportOptions, Schema, SubscriptionType};

/// The SDL of the schema, sorted so that the same schema gives the same text.
/// The text ends with one line feed.
pub fn export_sdl<Q, M, S>(schema: &Schema<Q, M, S>) -> String
where
    Q: ObjectType + 'static,
    M: ObjectType + 'static,
    S: SubscriptionType + 'static,
{
    let options = SDLExportOptions::new()
        .sorted_fields()
        .sorted_arguments()
        .sorted_enum_items();
    let sdl = schema.sdl_with_options(options);
    format!("{}\n", sdl.trim_end())
}
