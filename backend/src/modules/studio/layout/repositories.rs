use super::model::{
    CreateLayoutDto, LayoutEntity, UpdateLayoutDto,
};
use crate::modules::studio::layer::layer::model::{LayerEntity, LayerBlockEntity, LayerBlockDto, LayerPlaylistItemOverrideEntity, LayerWithBlocksDto};
use crate::db::DbPool;
use std::collections::HashMap;
use uuid::Uuid;

pub struct LayoutRepository;

impl LayoutRepository {
    pub async fn create(pool: &DbPool, dto: CreateLayoutDto) -> Result<LayoutEntity, sqlx::Error> {
        let corp_id = dto.corporation_id.unwrap_or_else(|| Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap());
        let layout = sqlx::query_as::<_, LayoutEntity>(
            r#"
            INSERT INTO studio_layouts (
                corporation_id, branch_id, created_by_user_id,
                name, description, canvas_width, canvas_height, orientation_id,
                background_color, background_image_url, resolution_id
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            RETURNING *
            "#,
        )
        .bind(corp_id)
        .bind(dto.branch_id)
        .bind(dto.created_by_user_id)
        .bind(dto.name)
        .bind(dto.description)
        .bind(dto.canvas_width.unwrap_or(1920))
        .bind(dto.canvas_height.unwrap_or(1080))
        .bind(dto.orientation_id)
        .bind(dto.background_color.unwrap_or_else(|| "#000000".to_string()))
        .bind(dto.background_image_url)
        .bind(dto.resolution_id)
        .fetch_one(pool)
        .await?;

        Ok(layout)
    }

    pub async fn find_by_id(pool: &DbPool, id: Uuid) -> Result<Option<LayoutEntity>, sqlx::Error> {
        let layout = sqlx::query_as::<_, LayoutEntity>("SELECT * FROM studio_layouts WHERE id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await?;

        Ok(layout)
    }

    pub async fn find_all(pool: &DbPool, corporation_id: Option<Uuid>) -> Result<Vec<LayoutEntity>, sqlx::Error> {
        let layouts = if let Some(corp_id) = corporation_id {
            sqlx::query_as::<_, LayoutEntity>(
                "SELECT * FROM studio_layouts WHERE corporation_id = $1 ORDER BY name ASC",
            )
            .bind(corp_id)
            .fetch_all(pool)
            .await?
        } else {
            sqlx::query_as::<_, LayoutEntity>(
                "SELECT * FROM studio_layouts ORDER BY name ASC",
            )
            .fetch_all(pool)
            .await?
        };

        Ok(layouts)
    }

    pub async fn update(
        pool: &DbPool,
        id: Uuid,
        dto: UpdateLayoutDto,
    ) -> Result<LayoutEntity, sqlx::Error> {
        let layout = sqlx::query_as::<_, LayoutEntity>(
            r#"
            UPDATE studio_layouts
            SET 
                name = COALESCE($2, name),
                description = COALESCE($3, description),
                canvas_width = COALESCE($4, canvas_width),
                canvas_height = COALESCE($5, canvas_height),
                orientation_id = COALESCE($6, orientation_id),
                background_color = COALESCE($7, background_color),
                background_image_url = COALESCE($8, background_image_url),
                resolution_id = COALESCE($9, resolution_id),
                updated_at = NOW()
            WHERE id = $1
            RETURNING *
            "#,
        )
        .bind(id)
        .bind(dto.name)
        .bind(dto.description)
        .bind(dto.canvas_width)
        .bind(dto.canvas_height)
        .bind(dto.orientation_id)
        .bind(dto.background_color)
        .bind(dto.background_image_url)
        .bind(dto.resolution_id)
        .fetch_one(pool)
        .await?;

        Ok(layout)
    }

    pub async fn delete(pool: &DbPool, id: Uuid) -> Result<bool, sqlx::Error> {
        let result = sqlx::query("DELETE FROM studio_layouts WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    pub async fn get_layers_by_layout_ids(
        pool: &DbPool,
        layout_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<LayerWithBlocksDto>>, sqlx::Error> {
        let mut by_layout: HashMap<Uuid, Vec<LayerWithBlocksDto>> = HashMap::new();
        if layout_ids.is_empty() {
            return Ok(by_layout);
        }

        let layers = sqlx::query_as::<_, LayerEntity>(
            "SELECT * FROM studio_layers WHERE layout_id = ANY($1) ORDER BY z_index ASC",
        )
        .bind(layout_ids)
        .fetch_all(pool)
        .await?;

        if layers.is_empty() {
            return Ok(by_layout);
        }

        let layer_ids: Vec<Uuid> = layers.iter().map(|l| l.id).collect();
        let blocks = sqlx::query_as::<_, LayerBlockEntity>(
            "SELECT * FROM studio_layer_blocks WHERE layer_id = ANY($1) ORDER BY order_index ASC",
        )
        .bind(&layer_ids)
        .fetch_all(pool)
        .await?;

        let mut overrides_by_block: HashMap<Uuid, Vec<LayerPlaylistItemOverrideEntity>> = HashMap::new();
        if !blocks.is_empty() {
            let block_ids: Vec<Uuid> = blocks.iter().map(|b| b.id).collect();
            let overrides = sqlx::query_as::<_, LayerPlaylistItemOverrideEntity>(
                "SELECT * FROM studio_layer_playlist_item_overrides WHERE layer_block_id = ANY($1)",
            )
            .bind(&block_ids)
            .fetch_all(pool)
            .await?;

            for ov in overrides {
                overrides_by_block.entry(ov.layer_block_id).or_default().push(ov);
            }
        }

        let mut blocks_by_layer: HashMap<Uuid, Vec<LayerBlockDto>> = HashMap::new();
        for block in blocks {
            let item_overrides = overrides_by_block.remove(&block.id).unwrap_or_default();
            blocks_by_layer.entry(block.layer_id).or_default().push(LayerBlockDto {
                block,
                item_overrides,
                playlist: None,
            });
        }

        for layer in layers {
            let lid = layer.layout_id;
            let block_dtos = blocks_by_layer.remove(&layer.id).unwrap_or_default();
            by_layout.entry(lid).or_default().push(LayerWithBlocksDto {
                layer,
                blocks: block_dtos,
            });
        }

        Ok(by_layout)
    }

    pub async fn get_layers_by_layout_id(
        pool: &DbPool,
        layout_id: Uuid,
    ) -> Result<Vec<LayerWithBlocksDto>, sqlx::Error> {
        let mut map = Self::get_layers_by_layout_ids(pool, &[layout_id]).await?;
        Ok(map.remove(&layout_id).unwrap_or_default())
    }
}
