use tonic::{Request, Response, Status};
use uuid::Uuid;
use sqlx::{PgPool, FromRow};
use std::str::FromStr;

use crate::grpc::proto::components::v1::album::album::{
    album_service_server::AlbumService as AlbumServiceTrait,
    CreateAlbumRequest, GetAlbumRequest, ListAlbumsRequest, ListAlbumsResponse,
    UpdateAlbumRequest, DeleteAlbumRequest, DeleteAlbumResponse, AlbumDetail,
};
use crate::grpc::proto::components::v1::album::photo::{
    album_photo_service_server::AlbumPhotoService as AlbumPhotoServiceTrait,
    AddAlbumPhotoRequest, DeleteAlbumPhotoRequest, DeleteAlbumPhotoResponse, AlbumPhoto,
};
use crate::grpc::proto::common::v1::PaginationResponse;

#[derive(FromRow)]
struct AlbumRow {
    id: Uuid,
    name: String,
    description: Option<String>,
    transition_effect: String,
    slide_duration_seconds: i32,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Clone)]
pub struct AlbumPhotoServiceImpl { pub pool: PgPool }

impl AlbumPhotoServiceImpl {
    pub fn new(pool: PgPool) -> Self { Self { pool } }
}

#[derive(FromRow)]
struct AlbumPhotoRow {
    id: Uuid,
    album_id: Uuid,
    media_item_id: Uuid,
    order_index: i32,
    caption: Option<String>,
    price_tag: String,
    created_at: chrono::DateTime<chrono::Utc>,
    media_name: String,
    original_filename: String,
    file_path: String,
    public_url: String,
    file_size_bytes: i64,
    mime_type: String,
    sha256_hash: String,
    media_type: String,
    width: i32,
    height: i32,
    duration_seconds: i32,
    thumbnail_url: Option<String>,
    media_created_at: chrono::DateTime<chrono::Utc>,
    media_updated_at: chrono::DateTime<chrono::Utc>,
}

pub struct AlbumServiceImpl {
    pub pool: PgPool,
}

impl AlbumServiceImpl {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn fetch_album_details_batch(&self, albums: Vec<AlbumRow>) -> Result<Vec<AlbumDetail>, Status> {
        if albums.is_empty() {
            return Ok(vec![]);
        }

        let album_ids: Vec<Uuid> = albums.iter().map(|a| a.id).collect();
        let photo_rows = sqlx::query_as::<_, AlbumPhotoRow>(
            r#"
            SELECT p.id, p.album_id, p.media_item_id, p.order_index, p.caption, p.price_tag, p.created_at,
                   m.name AS media_name, m.original_filename, m.file_path, m.public_url, m.file_size_bytes,
                   m.mime_type, m.sha256_hash, m.media_type, m.width, m.height, m.duration_seconds,
                   m.thumbnail_url, m.created_at AS media_created_at, m.updated_at AS media_updated_at
            FROM components_album_photos p
            JOIN studio_media_items m ON m.id = p.media_item_id
            WHERE p.album_id = ANY($1)
            ORDER BY p.order_index ASC, p.created_at ASC
            "#
        )
        .bind(&album_ids)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| Status::internal(e.to_string()))?;

        let duration_by_album: std::collections::HashMap<Uuid, i32> =
            albums.iter().map(|a| (a.id, a.slide_duration_seconds)).collect();

        let mut photos_by_album: std::collections::HashMap<Uuid, Vec<AlbumPhoto>> =
            std::collections::HashMap::new();
        for p in photo_rows {
            let slide_dur = duration_by_album.get(&p.album_id).copied().unwrap_or(5);
            let media_type = match p.media_type.to_lowercase().as_str() {
                "image" => crate::grpc::proto::studio::v1::media::MediaType::Image as i32,
                "video" => crate::grpc::proto::studio::v1::media::MediaType::Video as i32,
                "web" => crate::grpc::proto::studio::v1::media::MediaType::Web as i32,
                "audio" => crate::grpc::proto::studio::v1::media::MediaType::Audio as i32,
                _ => crate::grpc::proto::studio::v1::media::MediaType::Unspecified as i32,
            };
            photos_by_album.entry(p.album_id).or_default().push(AlbumPhoto {
                id: p.id.to_string(),
                album_id: p.album_id.to_string(),
                media_item_id: p.media_item_id.to_string(),
                order_index: p.order_index,
                caption: p.caption.unwrap_or_default(),
                duration_seconds: slide_dur,
                created_at: p.created_at.to_rfc3339(),
                media_item: Some(crate::grpc::proto::studio::v1::media::MediaItem {
                    id: p.media_item_id.to_string(),
                    name: p.media_name,
                    original_filename: p.original_filename,
                    file_path: p.file_path,
                    public_url: p.public_url,
                    file_size_bytes: p.file_size_bytes,
                    mime_type: p.mime_type,
                    sha256_hash: p.sha256_hash,
                    media_type,
                    width: p.width,
                    height: p.height,
                    duration_seconds: p.duration_seconds,
                    thumbnail_url: p.thumbnail_url.unwrap_or_default(),
                    created_at: p.media_created_at.to_rfc3339(),
                    updated_at: p.media_updated_at.to_rfc3339(),
                }),
                price_tag: p.price_tag,
            });
        }

        Ok(albums
            .into_iter()
            .map(|album| {
                let photos = photos_by_album.remove(&album.id).unwrap_or_default();
                AlbumDetail {
                    id: album.id.to_string(),
                    name: album.name,
                    description: album.description.unwrap_or_default(),
                    transition_effect: album.transition_effect,
                    slide_duration_seconds: album.slide_duration_seconds,
                    photos,
                    created_at: album.created_at.to_rfc3339(),
                    updated_at: album.updated_at.to_rfc3339(),
                }
            })
            .collect())
    }

    async fn fetch_album_detail(&self, id: Uuid, corp_id: Option<Uuid>) -> Result<AlbumDetail, Status> {
        let album = if let Some(cid) = corp_id {
            sqlx::query_as::<_, AlbumRow>(
                "SELECT id, name, description, transition_effect, slide_duration_seconds, created_at, updated_at FROM components_albums WHERE id = $1 AND corporation_id = $2"
            )
            .bind(id)
            .bind(cid)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| Status::internal(e.to_string()))?
        } else {
            sqlx::query_as::<_, AlbumRow>(
                "SELECT id, name, description, transition_effect, slide_duration_seconds, created_at, updated_at FROM components_albums WHERE id = $1"
            )
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| Status::internal(e.to_string()))?
        }
        .ok_or_else(|| Status::not_found("Album not found"))?;

        let photos = sqlx::query_as::<_, AlbumPhotoRow>(
            r#"
            SELECT p.id, p.album_id, p.media_item_id, p.order_index, p.caption, p.price_tag, p.created_at,
                   m.name AS media_name, m.original_filename, m.file_path, m.public_url, m.file_size_bytes,
                   m.mime_type, m.sha256_hash, m.media_type, m.width, m.height, m.duration_seconds,
                   m.thumbnail_url, m.created_at AS media_created_at, m.updated_at AS media_updated_at
            FROM components_album_photos p
            JOIN studio_media_items m ON m.id = p.media_item_id
            WHERE p.album_id = $1
            ORDER BY p.order_index ASC, p.created_at ASC
            "#
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| Status::internal(e.to_string()))?
        .into_iter()
        .map(|p| {
            let media_type = match p.media_type.to_lowercase().as_str() {
                "image" => crate::grpc::proto::studio::v1::media::MediaType::Image as i32,
                "video" => crate::grpc::proto::studio::v1::media::MediaType::Video as i32,
                "web" => crate::grpc::proto::studio::v1::media::MediaType::Web as i32,
                "audio" => crate::grpc::proto::studio::v1::media::MediaType::Audio as i32,
                _ => crate::grpc::proto::studio::v1::media::MediaType::Unspecified as i32,
            };
            AlbumPhoto {
                id: p.id.to_string(),
                album_id: p.album_id.to_string(),
                media_item_id: p.media_item_id.to_string(),
                order_index: p.order_index,
                caption: p.caption.unwrap_or_default(),
                duration_seconds: album.slide_duration_seconds,
                created_at: p.created_at.to_rfc3339(),
                media_item: Some(crate::grpc::proto::studio::v1::media::MediaItem {
                    id: p.media_item_id.to_string(),
                    name: p.media_name,
                    original_filename: p.original_filename,
                    file_path: p.file_path,
                    public_url: p.public_url,
                    file_size_bytes: p.file_size_bytes,
                    mime_type: p.mime_type,
                    sha256_hash: p.sha256_hash,
                    media_type,
                    width: p.width,
                    height: p.height,
                    duration_seconds: p.duration_seconds,
                    thumbnail_url: p.thumbnail_url.unwrap_or_default(),
                    created_at: p.media_created_at.to_rfc3339(),
                    updated_at: p.media_updated_at.to_rfc3339(),
                }),
                price_tag: p.price_tag,
            }
        })
        .collect();

        Ok(AlbumDetail {
            id: album.id.to_string(),
            name: album.name,
            description: album.description.unwrap_or_default(),
            transition_effect: album.transition_effect,
            slide_duration_seconds: album.slide_duration_seconds,
            photos,
            created_at: album.created_at.to_rfc3339(),
            updated_at: album.updated_at.to_rfc3339(),
        })
    }
}

#[tonic::async_trait]
impl AlbumServiceTrait for AlbumServiceImpl {
    async fn create_album(
        &self,
        request: Request<CreateAlbumRequest>,
    ) -> Result<Response<AlbumDetail>, Status> {
        let claims = crate::grpc::middleware::require_permission(&request, "can_manage_albums")?;
        let corp_id = claims.active_corporation_id()
            .and_then(|c| Uuid::parse_str(c).ok())
            .unwrap_or_else(|| Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap());
        let branch_id = claims.branch_id.as_deref().and_then(|b| Uuid::parse_str(b).ok());
        let user_id = Uuid::parse_str(&claims.sub).ok();

        let req = request.into_inner();
        if req.name.trim().is_empty() {
            return Err(Status::invalid_argument("Album name is required"));
        }
        let album_id = Uuid::new_v4();
        let transition = if req.transition_effect.is_empty() { "ken-burns".to_string() } else { req.transition_effect };
        let slide_duration = if req.slide_duration_seconds > 0 { req.slide_duration_seconds } else { 5 };
        let mut tx = self.pool.begin().await.map_err(|e| Status::internal(e.to_string()))?;

        sqlx::query(
            r#"
            INSERT INTO components_albums (id, corporation_id, branch_id, name, description, transition_effect, slide_duration_seconds, created_by_user_id)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            "#
        )
        .bind(album_id)
        .bind(corp_id)
        .bind(branch_id)
        .bind(&req.name)
        .bind(if req.description.trim().is_empty() { None } else { Some(&req.description) })
        .bind(&transition)
        .bind(slide_duration)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| Status::internal(e.to_string()))?;

        for p in req.photos {
            let media_id = Uuid::from_str(&p.media_item_id)
                .map_err(|_| Status::invalid_argument("Invalid media_item_id"))?;
            sqlx::query(
                r#"
                INSERT INTO components_album_photos (id, corporation_id, branch_id, album_id, media_item_id, order_index, caption, price_tag, created_by_user_id)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                "#
            )
            .bind(Uuid::new_v4())
            .bind(corp_id)
            .bind(branch_id)
            .bind(album_id)
            .bind(media_id)
            .bind(p.order_index)
            .bind(&p.caption)
            .bind(&p.price_tag)
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| Status::internal(e.to_string()))?;
        }

        tx.commit().await.map_err(|e| Status::internal(e.to_string()))?;
        self.fetch_album_detail(album_id, Some(corp_id)).await.map(Response::new)
    }

    async fn get_album(
        &self,
        request: Request<GetAlbumRequest>,
    ) -> Result<Response<AlbumDetail>, Status> {
        let claims = crate::grpc::middleware::require_permission(&request, "can_view_albums")?;
        let corp_id = claims.active_corporation_id().and_then(|c| Uuid::parse_str(c).ok());
        let id = Uuid::from_str(&request.into_inner().id).map_err(|_| Status::invalid_argument("Invalid id"))?;
        self.fetch_album_detail(id, corp_id).await.map(Response::new)
    }

    async fn list_albums(
        &self,
        request: Request<ListAlbumsRequest>,
    ) -> Result<Response<ListAlbumsResponse>, Status> {
        let claims = crate::grpc::middleware::require_permission(&request, "can_view_albums")?;
        let corp_id = claims.active_corporation_id().and_then(|c| Uuid::parse_str(c).ok());
        let req = request.into_inner();
        let search = format!("%{}%", req.search);

        let albums = if let Some(cid) = corp_id {
            sqlx::query_as::<_, AlbumRow>(
                "SELECT id, name, description, transition_effect, slide_duration_seconds, created_at, updated_at FROM components_albums WHERE corporation_id = $1 AND name ILIKE $2 ORDER BY created_at DESC LIMIT 50"
            )
            .bind(cid)
            .bind(&search)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query_as::<_, AlbumRow>(
                "SELECT id, name, description, transition_effect, slide_duration_seconds, created_at, updated_at FROM components_albums WHERE name ILIKE $1 ORDER BY created_at DESC LIMIT 50"
            )
            .bind(&search)
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|e| Status::internal(e.to_string()))?;

        let items = self.fetch_album_details_batch(albums).await?;

        Ok(Response::new(ListAlbumsResponse {
            items,
            pagination: Some(PaginationResponse {
                current_page: 1,
                limit: 50,
                total_items: 0,
                total_pages: 1,
            }),
        }))
    }

    async fn update_album(
        &self,
        request: Request<UpdateAlbumRequest>,
    ) -> Result<Response<AlbumDetail>, Status> {
        let claims = crate::grpc::middleware::require_permission(&request, "can_manage_albums")?;
        let corp_id = claims.active_corporation_id()
            .and_then(|c| Uuid::parse_str(c).ok())
            .unwrap_or_else(|| Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap());
        let branch_id = claims.branch_id.as_deref().and_then(|b| Uuid::parse_str(b).ok());
        let user_id = Uuid::parse_str(&claims.sub).ok();

        let req = request.into_inner();
        let id = Uuid::from_str(&req.id).map_err(|_| Status::invalid_argument("Invalid id"))?;

        let mut tx = self.pool.begin().await.map_err(|e| Status::internal(e.to_string()))?;
        let result = sqlx::query(
            r#"
            UPDATE components_albums
            SET name = COALESCE(NULLIF($3, ''), name),
                description = COALESCE(NULLIF($4, ''), description),
                transition_effect = COALESCE(NULLIF($5, ''), transition_effect),
                slide_duration_seconds = CASE WHEN $6 > 0 THEN $6 ELSE slide_duration_seconds END,
                updated_at = NOW()
            WHERE id = $1 AND corporation_id = $2
            "#
        )
        .bind(id)
        .bind(corp_id)
        .bind(&req.name)
        .bind(&req.description)
        .bind(&req.transition_effect)
        .bind(req.slide_duration_seconds)
        .execute(&mut *tx)
        .await
        .map_err(|e| Status::internal(e.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(Status::not_found("Album not found"));
        }

        sqlx::query("DELETE FROM components_album_photos WHERE album_id = $1 AND corporation_id = $2")
            .bind(id)
            .bind(corp_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| Status::internal(e.to_string()))?;

        for p in req.photos {
            let media_id = Uuid::from_str(&p.media_item_id)
                .map_err(|_| Status::invalid_argument("Invalid media_item_id"))?;
            sqlx::query(
                r#"
                INSERT INTO components_album_photos (id, corporation_id, branch_id, album_id, media_item_id, order_index, caption, price_tag, created_by_user_id)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                "#
            )
            .bind(Uuid::new_v4())
            .bind(corp_id)
            .bind(branch_id)
            .bind(id)
            .bind(media_id)
            .bind(p.order_index)
            .bind(&p.caption)
            .bind(&p.price_tag)
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| Status::internal(e.to_string()))?;
        }

        tx.commit().await.map_err(|e| Status::internal(e.to_string()))?;
        self.fetch_album_detail(id, Some(corp_id)).await.map(Response::new)
    }

    async fn delete_album(
        &self,
        request: Request<DeleteAlbumRequest>,
    ) -> Result<Response<DeleteAlbumResponse>, Status> {
        let claims = crate::grpc::middleware::require_permission(&request, "can_manage_albums")?;
        let corp_id = claims.active_corporation_id().and_then(|c| Uuid::parse_str(c).ok());
        let id = Uuid::from_str(&request.into_inner().id).map_err(|_| Status::invalid_argument("Invalid id"))?;
        let result = if let Some(cid) = corp_id {
            sqlx::query("DELETE FROM components_albums WHERE id = $1 AND corporation_id = $2")
                .bind(id)
                .bind(cid)
                .execute(&self.pool)
                .await
        } else {
            sqlx::query("DELETE FROM components_albums WHERE id = $1")
                .bind(id)
                .execute(&self.pool)
                .await
        }
        .map_err(|e| Status::internal(e.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(Status::not_found("Album not found"));
        }
        Ok(Response::new(DeleteAlbumResponse { success: true }))
    }
}

#[tonic::async_trait]
impl AlbumPhotoServiceTrait for AlbumPhotoServiceImpl {
    async fn add_album_photo(
        &self,
        request: Request<AddAlbumPhotoRequest>,
    ) -> Result<Response<AlbumPhoto>, Status> {
        let claims = crate::grpc::middleware::require_permission(&request, "can_manage_albums")?;
        let corp_id = claims.active_corporation_id()
            .and_then(|c| Uuid::parse_str(c).ok())
            .unwrap_or_else(|| Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap());
        let branch_id = claims.branch_id.as_deref().and_then(|b| Uuid::parse_str(b).ok());
        let user_id = Uuid::parse_str(&claims.sub).ok();

        let req = request.into_inner();
        let album_id = Uuid::from_str(&req.album_id).map_err(|_| Status::invalid_argument("Invalid album_id"))?;
        let media_id = Uuid::from_str(&req.media_item_id).map_err(|_| Status::invalid_argument("Invalid media_item_id"))?;
        let pid = Uuid::new_v4();

        sqlx::query(
            r#"
            INSERT INTO components_album_photos (id, corporation_id, branch_id, album_id, media_item_id, order_index, caption, price_tag, created_by_user_id)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            "#
        )
        .bind(pid)
        .bind(corp_id)
        .bind(branch_id)
        .bind(album_id)
        .bind(media_id)
        .bind(req.order_index)
        .bind(&req.caption)
        .bind(&req.price_tag)
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(|e| Status::internal(e.to_string()))?;

        Ok(Response::new(AlbumPhoto {
            id: pid.to_string(),
            album_id: album_id.to_string(),
            media_item_id: media_id.to_string(),
            order_index: req.order_index,
            caption: req.caption,
            duration_seconds: 5,
            created_at: chrono::Utc::now().to_rfc3339(),
            media_item: None,
            price_tag: req.price_tag,
        }))
    }

    async fn delete_album_photo(
        &self,
        request: Request<DeleteAlbumPhotoRequest>,
    ) -> Result<Response<DeleteAlbumPhotoResponse>, Status> {
        let claims = crate::grpc::middleware::require_permission(&request, "can_manage_albums")?;
        let corp_id = claims.active_corporation_id().and_then(|c| Uuid::parse_str(c).ok());
        let id = Uuid::from_str(&request.into_inner().id).map_err(|_| Status::invalid_argument("Invalid id"))?;
        let result = if let Some(cid) = corp_id {
            sqlx::query("DELETE FROM components_album_photos WHERE id = $1 AND corporation_id = $2")
                .bind(id)
                .bind(cid)
                .execute(&self.pool)
                .await
        } else {
            sqlx::query("DELETE FROM components_album_photos WHERE id = $1")
                .bind(id)
                .execute(&self.pool)
                .await
        }
        .map_err(|e| Status::internal(e.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(Status::not_found("Album photo not found"));
        }
        Ok(Response::new(DeleteAlbumPhotoResponse { success: true }))
    }
}
