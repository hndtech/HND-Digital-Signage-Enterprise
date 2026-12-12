use super::model::{
    AddPlaylistItemDto, CreatePlaylistDto, PlaylistEntity, PlaylistItemEntity,
    PlaylistItemWithMediaDto, UpdatePlaylistDto,
};
use crate::db::DbPool;
use std::collections::HashMap;
use uuid::Uuid;

pub struct PlaylistRepository;

impl PlaylistRepository {
    pub async fn create(
        pool: &DbPool,
        dto: CreatePlaylistDto,
    ) -> Result<PlaylistEntity, sqlx::Error> {
        let corp_id = dto.corporation_id.unwrap_or_else(|| Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap());
        let playlist = sqlx::query_as::<_, PlaylistEntity>(
            r#"
            INSERT INTO studio_playlists (corporation_id, branch_id, created_by_user_id, name, description, is_shuffle)
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING *
            "#,
        )
        .bind(corp_id)
        .bind(dto.branch_id)
        .bind(dto.created_by_user_id)
        .bind(dto.name)
        .bind(dto.description)
        .bind(dto.is_shuffle.unwrap_or(false))
        .fetch_one(pool)
        .await?;

        Ok(playlist)
    }

    pub async fn find_by_id(
        pool: &DbPool,
        id: Uuid,
    ) -> Result<Option<PlaylistEntity>, sqlx::Error> {
        let playlist = sqlx::query_as::<_, PlaylistEntity>(
            "SELECT * FROM studio_playlists WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(pool)
        .await?;

        Ok(playlist)
    }

    pub async fn find_all(pool: &DbPool, corporation_id: Option<Uuid>) -> Result<Vec<PlaylistEntity>, sqlx::Error> {
        let playlists = if let Some(corp_id) = corporation_id {
            sqlx::query_as::<_, PlaylistEntity>(
                "SELECT * FROM studio_playlists WHERE corporation_id = $1 ORDER BY name ASC",
            )
            .bind(corp_id)
            .fetch_all(pool)
            .await?
        } else {
            sqlx::query_as::<_, PlaylistEntity>(
                "SELECT * FROM studio_playlists ORDER BY name ASC",
            )
            .fetch_all(pool)
            .await?
        };

        Ok(playlists)
    }

    pub async fn update(
        pool: &DbPool,
        id: Uuid,
        dto: UpdatePlaylistDto,
    ) -> Result<PlaylistEntity, sqlx::Error> {
        let playlist = sqlx::query_as::<_, PlaylistEntity>(
            r#"
            UPDATE studio_playlists
            SET 
                name = COALESCE($2, name),
                description = COALESCE($3, description),
                is_shuffle = COALESCE($4, is_shuffle),
                updated_at = NOW()
            WHERE id = $1
            RETURNING *
            "#,
        )
        .bind(id)
        .bind(dto.name)
        .bind(dto.description)
        .bind(dto.is_shuffle)
        .fetch_one(pool)
        .await?;

        Ok(playlist)
    }

    pub async fn delete(pool: &DbPool, id: Uuid) -> Result<bool, sqlx::Error> {
        let result = sqlx::query("DELETE FROM studio_playlists WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    pub async fn get_items_by_playlist_ids(
        pool: &DbPool,
        playlist_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<PlaylistItemWithMediaDto>>, sqlx::Error> {
        let mut by_playlist: HashMap<Uuid, Vec<PlaylistItemWithMediaDto>> = HashMap::new();
        if playlist_ids.is_empty() {
            return Ok(by_playlist);
        }

        let rows = sqlx::query_as::<_, PlaylistItemWithMediaDto>(
            r#"
            SELECT 
                pi.id,
                pi.playlist_id,
                pi.media_item_id,
                m.name as media_name,
                m.public_url as media_url,
                m.media_type,
                pi.position,
                pi.duration_seconds,
                pi.transition_type,
                pi.is_muted
            FROM studio_playlist_items pi
            JOIN studio_media_items m ON m.id = pi.media_item_id
            WHERE pi.playlist_id = ANY($1)
            ORDER BY pi.position ASC
            "#,
        )
        .bind(playlist_ids)
        .fetch_all(pool)
        .await?;

        for row in rows {
            by_playlist.entry(row.playlist_id).or_default().push(row);
        }

        Ok(by_playlist)
    }

    pub async fn get_items(
        pool: &DbPool,
        playlist_id: Uuid,
    ) -> Result<Vec<PlaylistItemWithMediaDto>, sqlx::Error> {
        let mut map = Self::get_items_by_playlist_ids(pool, &[playlist_id]).await?;
        Ok(map.remove(&playlist_id).unwrap_or_default())
    }

    pub async fn add_item(
        pool: &DbPool,
        dto: AddPlaylistItemDto,
    ) -> Result<PlaylistItemEntity, sqlx::Error> {
        let max_pos: Option<i32> = sqlx::query_scalar(
            "SELECT MAX(position) FROM studio_playlist_items WHERE playlist_id = $1",
        )
        .bind(dto.playlist_id)
        .fetch_optional(pool)
        .await?
        .flatten();

        let next_pos = dto.position.unwrap_or(max_pos.unwrap_or(-1) + 1);

        let item = sqlx::query_as::<_, PlaylistItemEntity>(
            r#"
            INSERT INTO studio_playlist_items (playlist_id, media_item_id, position, duration_seconds, transition_type, is_muted, corporation_id)
            VALUES (
                $1,
                $2,
                $3,
                COALESCE($4, (SELECT duration_seconds FROM studio_media_items WHERE id = $2 AND duration_seconds > 0), 10),
                $5,
                COALESCE($6, false),
                (SELECT corporation_id FROM studio_playlists WHERE id = $1)
            )
            RETURNING *
            "#,
        )
        .bind(dto.playlist_id)
        .bind(dto.media_item_id)
        .bind(next_pos)
        .bind(dto.duration_seconds)
        .bind(dto.transition_type.unwrap_or_else(|| "none".to_string()))
        .bind(dto.is_muted)
        .fetch_one(pool)
        .await?;

        Ok(item)
    }

    pub async fn update_item(
        pool: &DbPool,
        id: Uuid,
        duration_seconds: Option<i32>,
        transition_type: Option<String>,
        position: Option<i32>,
        is_muted: Option<bool>,
    ) -> Result<PlaylistItemEntity, sqlx::Error> {
        let item = sqlx::query_as::<_, PlaylistItemEntity>(
            r#"
            UPDATE studio_playlist_items
            SET 
                duration_seconds = COALESCE($2, duration_seconds),
                transition_type = COALESCE($3, transition_type),
                position = COALESCE($4, position),
                is_muted = COALESCE($5, is_muted)
            WHERE id = $1
            RETURNING *
            "#,
        )
        .bind(id)
        .bind(duration_seconds)
        .bind(transition_type)
        .bind(position)
        .bind(is_muted)
        .fetch_one(pool)
        .await?;

        Ok(item)
    }

    pub async fn remove_item(pool: &DbPool, id: Uuid) -> Result<bool, sqlx::Error> {
        let result = sqlx::query("DELETE FROM studio_playlist_items WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await?;

        Ok(result.rows_affected() > 0)
    }

    pub async fn reorder_items(
        pool: &DbPool,
        _playlist_id: Uuid,
        item_ids_in_order: Vec<Uuid>,
    ) -> Result<(), sqlx::Error> {
        let mut tx = pool.begin().await?;

        for (idx, item_id) in item_ids_in_order.iter().enumerate() {
            sqlx::query(
                "UPDATE studio_playlist_items SET position = $1 WHERE id = $2",
            )
            .bind(idx as i32)
            .bind(item_id)
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;
        Ok(())
    }
}
