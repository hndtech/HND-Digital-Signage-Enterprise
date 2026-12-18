use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct LayerEntity {
    pub id: Uuid,
    pub layout_id: Uuid,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub z_index: i32,
    pub background_color: String,
    pub opacity: f64,
    pub overlay_color: String,
    pub overlay_opacity: f64,
    pub border_radius: i32,
    pub border_color: String,
    pub border_width: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct LayerBlockEntity {
    pub id: Uuid,
    pub layer_id: Uuid,
    pub playlist_id: Option<Uuid>,
    pub media_item_id: Option<Uuid>,
    pub ticker_id: Option<Uuid>,
    pub clock_id: Option<Uuid>,
    pub webview_id: Option<Uuid>,
    pub queue_id: Option<Uuid>,
    pub album_id: Option<Uuid>,
    pub live_stream_id: Option<Uuid>,
    pub start_time_seconds: i32,
    pub duration_seconds: i32,
    pub trim_start_seconds: i32,
    pub trim_end_seconds: Option<i32>,
    pub transition_id: Option<Uuid>,
    pub visual_filter_id: Option<Uuid>,
    pub order_index: i32,
    pub is_muted: bool,
    pub volume_level: i32,
    #[serde(default)]
    pub rotation: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct LayerPlaylistItemOverrideEntity {
    pub id: Uuid,
    pub layer_block_id: Uuid,
    pub playlist_item_id: Uuid,
    pub is_muted: Option<bool>,
    pub volume_level: Option<i32>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerBlockDto {
    #[serde(flatten)]
    pub block: LayerBlockEntity,
    pub item_overrides: Vec<LayerPlaylistItemOverrideEntity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playlist: Option<crate::modules::studio::playlist::model::PlaylistWithItemsDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerWithBlocksDto {
    #[serde(flatten)]
    pub layer: LayerEntity,
    pub blocks: Vec<LayerBlockDto>,
}

#[derive(Debug, Deserialize)]
pub struct CreateLayerDto {
    pub layout_id: Uuid,
    pub name: Option<String>,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub z_index: Option<i32>,
    pub background_color: Option<String>,
    pub opacity: Option<f64>,
    pub overlay_color: Option<String>,
    pub overlay_opacity: Option<f64>,
    pub border_radius: Option<i32>,
    pub border_color: Option<String>,
    pub border_width: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateLayerDto {
    pub name: Option<String>,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub z_index: Option<i32>,
    pub background_color: Option<String>,
    pub opacity: Option<f64>,
    pub overlay_color: Option<String>,
    pub overlay_opacity: Option<f64>,
    pub border_radius: Option<i32>,
    pub border_color: Option<String>,
    pub border_width: Option<i32>,
}
