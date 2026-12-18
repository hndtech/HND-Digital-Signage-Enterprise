use sqlx::PgPool;
use std::str::FromStr;
use tonic::{Request, Response, Status};
use uuid::Uuid;

use crate::grpc::proto::studio::v1::layer::{
    layer_service_server::LayerService as LayerServiceTrait,
    CreateLayerRequest, DeleteLayerRequest, DeleteLayerResponse,
    GetLayerRequest, Layer as ProtoLayer, LayerPlaylist,
    LayerPlaylistItemOverride, UpdateLayerRequest,
};

use crate::modules::studio::layer::layer::{
    model::{CreateLayerDto, LayerBlockDto, UpdateLayerDto},
    services::LayerService,
};

pub struct LayerServiceImpl {
    pub pool: PgPool,
}

impl LayerServiceImpl {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn map_layer_with_blocks(dto: crate::modules::studio::layer::layer::model::LayerWithBlocksDto) -> ProtoLayer {
        ProtoLayer {
            id: dto.layer.id.to_string(),
            layout_id: dto.layer.layout_id.to_string(),
            name: dto.layer.name,
            x: dto.layer.x,
            y: dto.layer.y,
            width: dto.layer.width,
            height: dto.layer.height,
            z_index: dto.layer.z_index,
            background_color: dto.layer.background_color,
            created_at: dto.layer.created_at.to_rfc3339(),
            updated_at: dto.layer.updated_at.to_rfc3339(),
            blocks: dto.blocks.into_iter().map(Self::map_layer_block).collect(),
            opacity: dto.layer.opacity as f32,
            overlay_color: dto.layer.overlay_color,
            overlay_opacity: dto.layer.overlay_opacity as f32,
            border_radius: dto.layer.border_radius,
            border_color: dto.layer.border_color,
            border_width: dto.layer.border_width,
        }
    }

    pub fn map_layer_block(dto: LayerBlockDto) -> LayerPlaylist {
        LayerPlaylist {
            id: dto.block.id.to_string(),
            layer_id: dto.block.layer_id.to_string(),
            playlist_id: dto.block.playlist_id.map(|id| id.to_string()).unwrap_or_default(),
            playlist: None, // Filled later if needed via JOIN
            media_item_id: dto.block.media_item_id.map(|id| id.to_string()).unwrap_or_default(),
            media_item: None, // Filled later if needed via JOIN
            start_time_seconds: dto.block.start_time_seconds,
            duration_seconds: dto.block.duration_seconds,
            trim_start_seconds: dto.block.trim_start_seconds,
            trim_end_seconds: dto.block.trim_end_seconds,
            transition_id: dto.block.transition_id.map(|id| id.to_string()),
            visual_filter_id: dto.block.visual_filter_id.map(|id| id.to_string()),
            order_index: dto.block.order_index,
            is_muted: dto.block.is_muted,
            volume_level: dto.block.volume_level,
            created_at: dto.block.created_at.to_rfc3339(),
            item_overrides: dto
                .item_overrides
                .into_iter()
                .map(|ov| LayerPlaylistItemOverride {
                    id: ov.id.to_string(),
                    layer_playlist_id: ov.layer_block_id.to_string(),
                    playlist_item_id: ov.playlist_item_id.to_string(),
                    is_muted: ov.is_muted.unwrap_or(false),
                    volume_level: ov.volume_level.unwrap_or(100),
                })
                .collect(),
            ticker_id: dto.block.ticker_id.map(|id| id.to_string()),
            clock_id: dto.block.clock_id.map(|id| id.to_string()),
            webview_id: dto.block.webview_id.map(|id| id.to_string()),
            queue_id: dto.block.queue_id.map(|id| id.to_string()),
            album_id: dto.block.album_id.map(|id| id.to_string()),
            live_stream_id: dto.block.live_stream_id.map(|id| id.to_string()),
            transition: None,
            visual_filter: None,
            widget_data_json: None,
            rotation: dto.block.rotation,
        }
    }
}

#[tonic::async_trait]
impl LayerServiceTrait for LayerServiceImpl {
    async fn create_layer(
        &self,
        request: Request<CreateLayerRequest>,
    ) -> Result<Response<ProtoLayer>, Status> {
        let _claims = crate::grpc::middleware::require_permission(&request, "can_manage_layouts")?;
        let req = request.into_inner();
        let layout_id = Uuid::from_str(&req.layout_id)
            .map_err(|_| Status::invalid_argument("Invalid layout_id"))?;

        let dto = CreateLayerDto {
            layout_id,
            name: if req.name.is_empty() { None } else { Some(req.name) },
            x: req.x,
            y: req.y,
            width: req.width,
            height: req.height,
            z_index: Some(req.z_index),
            background_color: if req.background_color.is_empty() { None } else { Some(req.background_color) },
            opacity: if req.opacity > 0.0 { Some(req.opacity as f64) } else { Some(1.0) },
            overlay_color: if req.overlay_color.is_empty() { None } else { Some(req.overlay_color) },
            overlay_opacity: Some(req.overlay_opacity as f64),
            border_radius: Some(req.border_radius),
            border_color: if req.border_color.is_empty() { None } else { Some(req.border_color) },
            border_width: Some(req.border_width),
        };

        let layer = LayerService::create_layer(&self.pool, dto)
            .await
            .map_err(|e| Status::internal(e.to_string()))?;

        let full_dto = crate::modules::studio::layer::layer::model::LayerWithBlocksDto {
            layer,
            blocks: vec![],
        };

        Ok(Response::new(Self::map_layer_with_blocks(full_dto)))
    }

    async fn get_layer(
        &self,
        request: Request<GetLayerRequest>,
    ) -> Result<Response<ProtoLayer>, Status> {
        let _claims = crate::grpc::middleware::require_permission(&request, "can_view_layouts")?;
        let req = request.into_inner();
        let layer_id = Uuid::from_str(&req.id)
            .map_err(|_| Status::invalid_argument("Invalid layer id"))?;

        let layer = LayerService::get_layer_by_id(&self.pool, layer_id)
            .await
            .map_err(|e| Status::internal(e.to_string()))?;

        let full_dto = crate::modules::studio::layer::layer::model::LayerWithBlocksDto {
            layer,
            blocks: vec![],
        };

        Ok(Response::new(Self::map_layer_with_blocks(full_dto)))
    }

    
    async fn list_layers(
        &self,
        request: Request<crate::grpc::proto::studio::v1::layer::ListLayersRequest>,
    ) -> Result<Response<crate::grpc::proto::studio::v1::layer::ListLayersResponse>, Status> {
        let _claims = crate::grpc::middleware::require_permission(&request, "can_view_layouts")?;
        Ok(Response::new(crate::grpc::proto::studio::v1::layer::ListLayersResponse {
            layers: vec![],
            total: 0,
            page: 1,
            limit: 10,
        }))
    }

    async fn update_layer(
        &self,
        request: Request<UpdateLayerRequest>,
    ) -> Result<Response<ProtoLayer>, Status> {
        let _claims = crate::grpc::middleware::require_permission(&request, "can_manage_layouts")?;
        let req = request.into_inner();
        let layer_id = Uuid::from_str(&req.id)
            .map_err(|_| Status::invalid_argument("Invalid layer id"))?;

        let dto = UpdateLayerDto {
            name: if req.name.is_empty() { None } else { Some(req.name) },
            x: Some(req.x),
            y: Some(req.y),
            width: Some(req.width),
            height: Some(req.height),
            z_index: Some(req.z_index),
            background_color: if req.background_color.is_empty() { None } else { Some(req.background_color) },
            opacity: if req.opacity > 0.0 { Some(req.opacity as f64) } else { None },
            overlay_color: if req.overlay_color.is_empty() { None } else { Some(req.overlay_color) },
            overlay_opacity: Some(req.overlay_opacity as f64),
            border_radius: Some(req.border_radius),
            border_color: if req.border_color.is_empty() { None } else { Some(req.border_color) },
            border_width: Some(req.border_width),
        };

        let layer = LayerService::update_layer(&self.pool, layer_id, dto)
            .await
            .map_err(|e| Status::internal(e.to_string()))?;

        let full_dto = crate::modules::studio::layer::layer::model::LayerWithBlocksDto {
            layer,
            blocks: vec![],
        };

        Ok(Response::new(Self::map_layer_with_blocks(full_dto)))
    }

    async fn delete_layer(
        &self,
        request: Request<DeleteLayerRequest>,
    ) -> Result<Response<DeleteLayerResponse>, Status> {
        let _claims = crate::grpc::middleware::require_permission(&request, "can_manage_layouts")?;
        let req = request.into_inner();
        let layer_id = Uuid::from_str(&req.id)
            .map_err(|_| Status::invalid_argument("Invalid layer id"))?;

        let success = LayerService::delete_layer(&self.pool, layer_id)
            .await
            .map_err(|e| Status::internal(e.to_string()))?;

        Ok(Response::new(DeleteLayerResponse { success }))
    }
}
