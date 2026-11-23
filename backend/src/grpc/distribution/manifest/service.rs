use tonic::{Request, Response, Status};
use uuid::Uuid;
use crate::db::DbPool;
use crate::modules::distribution::manifest::model::CompiledManifestDto;
use crate::modules::distribution::manifest::services::ManifestService;
use crate::grpc::proto::distribution::v1::manifest::{
    manifest_service_server::ManifestService as ManifestServiceTrait,
    CompiledManifest, ManifestAsset, GetActiveManifestRequest, GetActiveManifestResponse,
    AssignLayoutToDeviceRequest, AssignLayoutToDeviceResponse,
};
use crate::grpc::proto::studio::v1::layout::Layout;
use crate::grpc::proto::studio::v1::layer::{Layer, LayerPlaylist};

pub struct ManifestServiceImpl {
    pub pool: DbPool,
    pub stream_manager: crate::modules::distribution::stream::services::StreamConnectionManager,
}

impl ManifestServiceImpl {
    pub fn new(pool: DbPool, stream_manager: crate::modules::distribution::stream::services::StreamConnectionManager) -> Self {
        Self { pool, stream_manager }
    }

    async fn fetch_widget_data_json(
        pool: &DbPool,
        queue_id: Option<Uuid>,
        ticker_id: Option<Uuid>,
        clock_id: Option<Uuid>,
        webview_id: Option<Uuid>,
        album_id: Option<Uuid>,
        live_stream_id: Option<Uuid>,
    ) -> Result<Option<String>, Status> {
        if let Some(qid) = queue_id {
            let queue_service = crate::grpc::components::queue::service::QueueServiceImpl::new(pool.clone());
            if let Ok(detail) = queue_service.fetch_display_detail(qid).await {
                let items_arr: Vec<_> = detail.items.iter().map(|it| serde_json::json!({
                    "id": it.id,
                    "queueDisplayId": it.queue_display_id,
                    "itemType": it.item_type,
                    "name": it.name,
                    "x": it.x,
                    "y": it.y,
                    "width": it.width,
                    "height": it.height,
                    "zIndex": it.z_index,
                    "backgroundColor": it.background_color,
                    "textColor": it.text_color,
                    "fontSize": it.font_size,
                    "fontWeight": it.font_weight,
                    "textAlign": it.text_align,
                    "templateContent": it.template_content,
                    "configJson": it.config_json,
                    "isVisible": it.is_visible,
                    "opacity": it.opacity,
                    "borderRadius": it.border_radius,
                    "borderColor": it.border_color,
                    "borderWidth": it.border_width,
                })).collect();

                let counters_arr: Vec<_> = detail.counters.iter().map(|c| serde_json::json!({
                    "id": c.id,
                    "queueDisplayId": c.queue_display_id,
                    "counterNumber": c.counter_number,
                    "counterName": c.counter_name,
                    "operatorName": c.operator_name,
                    "isActive": c.is_active,
                    "currentTicketNumber": c.current_ticket_number,
                    "lastCalledAt": c.last_called_at,
                    "status": c.status,
                    "statusNote": c.status_note,
                })).collect();

                let audios_arr: Vec<_> = detail.audios.iter().map(|a| serde_json::json!({
                    "id": a.id,
                    "queueDisplayId": a.queue_display_id,
                    "name": a.name,
                    "audioType": a.audio_type,
                    "mediaItemId": a.media_item_id,
                    "fileUrl": a.file_url,
                    "volumePercent": a.volume_percent,
                    "isActive": a.is_active,
                })).collect();

                let primary_counter = detail.counters.first();
                let counter_status = primary_counter.map(|c| c.status.as_str()).unwrap_or("ACTIVE");
                let counter_name = primary_counter.map(|c| c.counter_name.as_str()).unwrap_or("LOKET 01");

                let json_val = serde_json::json!({
                    "id": detail.id,
                    "name": detail.name,
                    "prefix": detail.prefix,
                    "canvasWidth": detail.canvas_width,
                    "canvasHeight": detail.canvas_height,
                    "backgroundColor": detail.background_color,
                    "backgroundImageUrl": detail.background_image_url,
                    "themePreset": detail.theme_preset,
                    "autoRecallEnabled": detail.auto_recall_enabled,
                    "opacity": detail.opacity,
                    "overlayColor": detail.overlay_color,
                    "overlayOpacity": detail.overlay_opacity,
                    "sectorType": detail.sector_type,
                    "ticketLabel": detail.ticket_label,
                    "counterLabel": detail.counter_label,
                    "ttsTemplateCall": detail.tts_template_call,
                    "ttsTemplateRecall": detail.tts_template_recall,
                    "ttsTemplateBreak": detail.tts_template_break,
                    "currentSequence": detail.current_sequence,
                    "waitingTicketsCount": detail.waiting_tickets_count,
                    "latestCalledNumber": detail.latest_called_number,
                    "status": counter_status,
                    "counterStatus": counter_status,
                    "currentCounterName": counter_name,
                    "itemsList": items_arr,
                    "countersList": counters_arr,
                    "audios": audios_arr
                });
                return Ok(Some(json_val.to_string()));
            }
        }

        if let Some(aid) = album_id {
            #[derive(sqlx::FromRow)]
            struct AlbumManifestPhoto {
                media_item_id: Uuid,
                name: String,
                promo_badge: Option<String>,
                price_tag: String,
                position: i32,
            }

            let Some((name, description, transition_effect, slide_duration_seconds)) =
                sqlx::query_as::<_, (String, String, String, i32)>(
                    "SELECT name, description, transition_effect, slide_duration_seconds FROM components_albums WHERE id = $1"
                )
                .bind(aid)
                .fetch_optional(pool)
                .await
                .map_err(|e| Status::internal(e.to_string()))?
            else {
                return Err(Status::not_found("Album not found"));
            };
            let photos = sqlx::query_as::<_, AlbumManifestPhoto>(
                r#"
                SELECT p.media_item_id, m.name, p.caption AS promo_badge, p.price_tag, p.order_index AS position
                FROM components_album_photos p
                JOIN studio_media_items m ON m.id = p.media_item_id
                WHERE p.album_id = $1
                ORDER BY p.order_index ASC, p.created_at ASC
                "#
            )
            .bind(aid)
            .fetch_all(pool)
            .await
            .map_err(|e| Status::internal(e.to_string()))?;

            return Ok(Some(serde_json::json!({
                "id": aid.to_string(),
                "name": name,
                "description": description,
                "transitionEffect": transition_effect,
                "slideDurationSeconds": slide_duration_seconds,
                "photos": photos.into_iter().map(|photo| serde_json::json!({
                    "mediaItemId": photo.media_item_id.to_string(),
                    "title": photo.name,
                    "promoBadge": photo.promo_badge,
                    "priceTag": photo.price_tag,
                    "position": photo.position,
                    "durationSeconds": slide_duration_seconds,
                })).collect::<Vec<_>>(),
            }).to_string()));
        }

        if let Some(tid) = ticker_id {
            #[derive(sqlx::FromRow)]
            struct TickerManifestRow {
                id: Uuid,
                name: String,
                text_content: String,
                badge_label: Option<String>,
                speed: String,
                font_size: i32,
                background_color: String,
                text_color: String,
                badge_bg_color: Option<String>,
                badge_text_color: Option<String>,
            }

            let row = sqlx::query_as::<_, TickerManifestRow>(
                "SELECT id, name, text_content, badge_label, speed, font_size, background_color, text_color, badge_bg_color, badge_text_color FROM components_tickers WHERE id = $1"
            )
            .bind(tid)
            .fetch_optional(pool)
            .await
            .map_err(|e| Status::internal(e.to_string()))?
            .ok_or_else(|| Status::not_found("Ticker not found"))?;

            let json_val = serde_json::json!({
                "id": row.id.to_string(),
                "name": row.name,
                "badge": row.badge_label.unwrap_or_default(),
                "messages": [row.text_content],
                "speed": row.speed,
                "theme": "blue",
                "fontSize": row.font_size,
                "backgroundColor": row.background_color,
                "textColor": row.text_color,
                "badgeBackgroundColor": row.badge_bg_color.unwrap_or_else(|| "#2563eb".to_string()),
                "badgeTextColor": row.badge_text_color.unwrap_or_else(|| "#ffffff".to_string()),
                "borderColor": "#60a5fa",
                "borderRadius": 8,
            });
            return Ok(Some(json_val.to_string()));
        }

        if let Some(cid) = clock_id {
            #[derive(sqlx::FromRow)]
            struct ClockManifestRow {
                id: Uuid,
                name: String,
                timezone: String,
                clock_format: String,
                show_seconds: bool,
                show_date: bool,
                font_size: i32,
                background_color: String,
                text_color: String,
                weather_city: Option<String>,
            }

            let row = sqlx::query_as::<_, ClockManifestRow>(
                "SELECT id, name, timezone, clock_format, show_seconds, show_date, font_size, background_color, text_color, weather_city FROM components_clocks WHERE id = $1"
            )
            .bind(cid)
            .fetch_optional(pool)
            .await
            .map_err(|e| Status::internal(e.to_string()))?
            .ok_or_else(|| Status::not_found("Clock not found"))?;

            let timezone = row.timezone;
            let legacy_glass = (row.background_color == "transparent" && row.text_color == "#ffffff")
                || (row.background_color == "#1a2233"
                    && matches!(row.text_color.as_str(), "#ffffff" | "#f8fafc"));
            let background_color = if legacy_glass || row.background_color == "#1a2233" {
                "#e9eef4"
            } else {
                &row.background_color
            };
            let text_color = if legacy_glass { "#0f172a" } else { &row.text_color };
            let theme = match background_color {
                "#1a2233" | "#e9eef4" => "glass",
                "#0f172a" => "dark",
                "#064e3b" => "emerald",
                "#78350f" => "gold",
                _ => "glass",
            };
            let is_glass = theme == "glass";
            let json_val = serde_json::json!({
                "id": row.id.to_string(),
                "name": row.name,
                "city": row.weather_city.unwrap_or_else(|| timezone.clone()),
                "timezone": timezone,
                "showSeconds": row.show_seconds,
                "showDate": row.show_date,
                "is24Hour": row.clock_format.contains("24"),
                "theme": theme,
                "backgroundColor": background_color,
                "textColor": text_color,
                "subtitleColor": if is_glass { "#526175" } else { "#94a3b8" },
                "borderColor": if is_glass { "#d5dee9" } else { "#1e3a8a" },
                "borderRadius": 12,
                "timeFontSize": row.font_size,
                "dateFontSize": 14,
            });
            return Ok(Some(json_val.to_string()));
        }

        if let Some(wid) = webview_id {
            #[derive(sqlx::FromRow)]
            struct WebviewManifestRow {
                id: Uuid,
                name: String,
                url: String,
                refresh_interval_seconds: i32,
                zoom_scale: i32,
                bypass_cache: bool,
                orientation: String,
            }

            if let Ok(Some(row)) = sqlx::query_as::<_, WebviewManifestRow>(
                "SELECT id, name, url, refresh_interval_seconds, zoom_scale, bypass_cache, orientation FROM components_webviews WHERE id = $1"
            )
            .bind(wid)
            .fetch_optional(pool).await {
                let json_val = serde_json::json!({
                    "id": row.id.to_string(),
                    "name": row.name,
                    "url": row.url,
                    "refreshIntervalSeconds": row.refresh_interval_seconds,
                    "zoomScale": row.zoom_scale,
                    "zoomPercent": row.zoom_scale,
                    "bypassCache": row.bypass_cache,
                    "orientation": row.orientation,
                });
                return Ok(Some(json_val.to_string()));
            }
        }

        if let Some(lsid) = live_stream_id {
            #[derive(sqlx::FromRow)]
            struct LiveStreamManifestRow {
                id: Uuid,
                name: String,
                description: String,
                stream_mode: String,
                source_type: String,
                source_url: String,
                server_hls_endpoint: String,
                is_relay_active: bool,
                auto_reconnect: bool,
                low_latency_mode: bool,
                is_muted: bool,
                poster_image_url: String,
            }

            if let Ok(Some(row)) = sqlx::query_as::<_, LiveStreamManifestRow>(
                "SELECT id, name, description, stream_mode, source_type, source_url, server_hls_endpoint, is_relay_active, auto_reconnect, low_latency_mode, is_muted, poster_image_url FROM components_live_streams WHERE id = $1"
            )
            .bind(lsid)
            .fetch_optional(pool).await {
                let effective_url = if row.stream_mode == "SERVER_HOSTED_HLS" && row.is_relay_active {
                    if row.server_hls_endpoint.is_empty() {
                        format!("/streams/{}/whep", row.id)
                    } else {
                        row.server_hls_endpoint.clone()
                    }
                } else {
                    row.source_url.clone()
                };
                let json_val = serde_json::json!({
                    "id": row.id.to_string(),
                    "name": row.name,
                    "description": row.description,
                    "streamMode": row.stream_mode,
                    "sourceType": row.source_type,
                    "sourceUrl": row.source_url,
                    "serverHlsEndpoint": row.server_hls_endpoint,
                    "effectivePlaybackUrl": effective_url,
                    "isRelayActive": row.is_relay_active,
                    "autoReconnect": row.auto_reconnect,
                    "lowLatencyMode": row.low_latency_mode,
                    "isMuted": row.is_muted,
                    "posterImageUrl": row.poster_image_url,
                });
                return Ok(Some(json_val.to_string()));
            }
        }

        Ok(None)
    }

    async fn map_compiled_manifest(
        pool: &DbPool,
        dto: CompiledManifestDto,
    ) -> Result<CompiledManifest, Status> {
        let mut layers = Vec::new();
        for z in dto.layers {
            let mut blocks = Vec::new();
            for b in z.blocks {
                let duration = if b.block.duration_seconds > 0 {
                    b.block.duration_seconds
                } else if let Some(ref pl) = b.playlist {
                    pl.total_duration_seconds
                } else {
                    10
                };
                let fallback_media_id = b.block.media_item_id
                    .map(|id| id.to_string())
                    .or_else(|| b.playlist.as_ref().and_then(|pl| pl.items.first().map(|i| i.media_item_id.to_string())))
                    .unwrap_or_default();
                let proto_playlist = b.playlist.map(|pl| crate::grpc::proto::studio::v1::playlist::playlist::Playlist {
                    id: pl.playlist.id.to_string(),
                    name: pl.playlist.name,
                    description: pl.playlist.description.unwrap_or_default(),
                    is_shuffle: pl.playlist.is_shuffle,
                    items: pl.items.into_iter().map(|item| crate::grpc::proto::studio::v1::playlist::item::PlaylistItem {
                        id: item.id.to_string(),
                        playlist_id: item.playlist_id.to_string(),
                        media_item_id: item.media_item_id.to_string(),
                        media_item: None,
                        position: item.position,
                        duration_seconds: item.duration_seconds,
                        transition_type: item.transition_type,
                        created_at: "".to_string(),
                        is_muted: item.is_muted,
                    }).collect(),
                    total_duration_seconds: pl.total_duration_seconds,
                    created_at: pl.playlist.created_at.to_rfc3339(),
                    updated_at: pl.playlist.updated_at.to_rfc3339(),
                });

                let widget_data_json = Self::fetch_widget_data_json(
                    pool,
                    b.block.queue_id,
                    b.block.ticker_id,
                    b.block.clock_id,
                    b.block.webview_id,
                    b.block.album_id,
                    b.block.live_stream_id,
                ).await?;

                blocks.push(LayerPlaylist {
                    id: b.block.id.to_string(),
                    layer_id: z.layer.id.to_string(),
                    volume_level: b.block.volume_level,
                    playlist_id: b.block.playlist_id.map(|id| id.to_string()).unwrap_or_default(),
                    media_item_id: fallback_media_id,
                    playlist: proto_playlist,
                    media_item: None,
                    start_time_seconds: b.block.start_time_seconds,
                    duration_seconds: duration,
                    trim_start_seconds: b.block.trim_start_seconds,
                    trim_end_seconds: b.block.trim_end_seconds,
                    transition_id: b.block.transition_id.map(|id| id.to_string()),
                    visual_filter_id: b.block.visual_filter_id.map(|id| id.to_string()),
                    order_index: b.block.order_index,
                    is_muted: b.block.is_muted,
                    ticker_id: b.block.ticker_id.map(|id| id.to_string()),
                    clock_id: b.block.clock_id.map(|id| id.to_string()),
                    webview_id: b.block.webview_id.map(|id| id.to_string()),
                    queue_id: b.block.queue_id.map(|id| id.to_string()),
                    album_id: b.block.album_id.map(|id| id.to_string()),
                    live_stream_id: b.block.live_stream_id.map(|id| id.to_string()),
                    created_at: b.block.created_at.to_rfc3339(),
                    item_overrides: b.item_overrides.into_iter().map(|o| {
                        crate::grpc::proto::studio::v1::layer::LayerPlaylistItemOverride {
                            id: o.id.to_string(),
                            layer_playlist_id: o.layer_block_id.to_string(),
                            playlist_item_id: o.playlist_item_id.to_string(),
                            is_muted: o.is_muted.unwrap_or(false),
                            volume_level: o.volume_level.unwrap_or(100),
                        }
                    }).collect(),
                    transition: None,
                    visual_filter: None,
                    widget_data_json,
                });
            }

            layers.push(Layer {
                id: z.layer.id.to_string(),
                layout_id: dto.layout_id.to_string(),
                name: z.layer.name,
                x: z.layer.x,
                y: z.layer.y,
                width: z.layer.width,
                height: z.layer.height,
                z_index: z.layer.z_index,
                background_color: z.layer.background_color,
                opacity: z.layer.opacity as f32,
                overlay_color: z.layer.overlay_color,
                overlay_opacity: z.layer.overlay_opacity as f32,
                border_radius: z.layer.border_radius,
                border_color: z.layer.border_color,
                border_width: z.layer.border_width,
                blocks,
                created_at: "".to_string(),
                updated_at: "".to_string(),
            });
        }

        let orientation = Some(crate::grpc::proto::common::v1::orientation::Orientation {
            id: String::new(),
            name: dto.orientation.clone(),
            value: dto.orientation.clone(),
            created_at: String::new(),
            updated_at: String::new(),
        });

        let layout = Layout {
            id: dto.layout_id.to_string(),
            name: dto.layout_name,
            description: "".to_string(),
            canvas_width: dto.canvas_width,
            canvas_height: dto.canvas_height,
            orientation,
            background_color: dto.background_color,
            background_image_url: dto.background_image_url.unwrap_or_default(),
            layers,
            created_at: dto.generated_at.clone(),
            updated_at: dto.generated_at.clone(),
            resolution_id: dto.resolution_id.map(|id| id.to_string()),
            version_hash: Some(dto.version_hash.clone()),
            scheduled_version_hash: None,
            is_schedule_synced: true,
        };

        let required_assets = dto.required_assets.into_iter().map(|a| {
            let media_type = match a.media_type.to_lowercase().as_str() {
                "image" => crate::grpc::proto::studio::v1::media::MediaType::Image as i32,
                "video" => crate::grpc::proto::studio::v1::media::MediaType::Video as i32,
                "web" => crate::grpc::proto::studio::v1::media::MediaType::Web as i32,
                "audio" => crate::grpc::proto::studio::v1::media::MediaType::Audio as i32,
                _ => crate::grpc::proto::studio::v1::media::MediaType::Unspecified as i32,
            };
            ManifestAsset {
                media_id: a.media_id.to_string(),
                url: a.url,
                sha256_hash: a.sha256_hash,
                file_size_bytes: a.file_size_bytes,
                local_filename: a.local_filename,
                media_type,
            }
        }).collect();

        let power_schedule = dto.power_schedule.map(|ps| {
            crate::grpc::proto::distribution::v1::manifest::DevicePowerSchedule {
                enabled: ps.enabled,
                sleep_time: ps.sleep_time,
                wake_time: ps.wake_time,
            }
        });

        Ok(CompiledManifest {
            manifest_id: dto.manifest_id.to_string(),
            device_id: dto.device_id.to_string(),
            version_hash: dto.version_hash,
            generated_at: dto.generated_at,
            layout: Some(layout),
            required_assets,
            total_download_size_bytes: dto.total_download_size_bytes,
            is_canary: dto.is_canary,
            power_schedule,
        })
    }
}

#[tonic::async_trait]
impl ManifestServiceTrait for ManifestServiceImpl {
    async fn get_active_manifest(
        &self,
        request: Request<GetActiveManifestRequest>,
    ) -> Result<Response<GetActiveManifestResponse>, Status> {
        let req = request.into_inner();
        let device_id = Uuid::parse_str(&req.device_id)
            .map_err(|_| Status::invalid_argument("ID Device tidak valid"))?;

        // Validate device token if registered
        let device = crate::modules::hardware::device::repositories::DeviceRepository::find_by_id(&self.pool, device_id)
            .await
            .map_err(|e| Status::internal(e.to_string()))?
            .ok_or_else(|| Status::not_found("Device not found"))?;

        if let Some(expected_hash) = &device.device_token_hash {
            if !req.device_token.is_empty() {
                use sha2::{Digest, Sha256};
                let mut hasher = Sha256::new();
                hasher.update(req.device_token.as_bytes());
                let computed_hash = hex::encode(hasher.finalize());
                if &computed_hash != expected_hash {
                    return Err(Status::unauthenticated("Invalid device token"));
                }
            } else {
                tracing::warn!("Device {} requested manifest without device_token", device_id);
            }
        }

        let client_hash = if req.client_current_hash.is_empty() {
            None
        } else {
            Some(req.client_current_hash)
        };

        let sync_res = ManifestService::get_manifest_for_device(
            &self.pool,
            device_id,
            client_hash,
            false,
        )
            .await
            .map_err(Status::from)?;

        let manifest = match sync_res.manifest {
            Some(dto) => Some(Self::map_compiled_manifest(&self.pool, dto).await?),
            None => None,
        };

        Ok(Response::new(GetActiveManifestResponse {
            is_up_to_date: sync_res.is_up_to_date,
            manifest,
        }))
    }

    async fn assign_layout_to_device(
        &self,
        request: Request<AssignLayoutToDeviceRequest>,
    ) -> Result<Response<AssignLayoutToDeviceResponse>, Status> {
        let _claims = crate::grpc::middleware::require_permission(&request, "can_manage_distribution")?;
        let req = request.into_inner();
        let device_id = Uuid::parse_str(&req.device_id)
            .map_err(|_| Status::invalid_argument("ID Device tidak valid"))?;
        let layout_id = Uuid::parse_str(&req.layout_id)
            .map_err(|_| Status::invalid_argument("ID Layout tidak valid"))?;

        ManifestService::assign_layout(&self.pool, device_id, layout_id)
            .await
            .map_err(Status::from)?;

        let sync_res =
            ManifestService::get_manifest_for_device(&self.pool, device_id, None, true)
            .await
            .map_err(Status::from)?;

        let hash = if let Some(manifest) = sync_res.manifest {
            let hash = manifest.version_hash.clone();
            if manifest.layout_id == layout_id {
                let snapshot = serde_json::to_value(manifest).map_err(|e| {
                    Status::internal(format!("Failed to serialize assigned manifest: {e}"))
                })?;
                crate::modules::distribution::manifest::repositories::ManifestRepository::save_assigned_layout_manifest(
                    &self.pool,
                    device_id,
                    &hash,
                    snapshot,
                )
                .await
                .map_err(|e| Status::internal(format!("Failed to save assigned manifest: {e}")))?;
            }
            hash
        } else {
            String::new()
        };

        // Kirim sinyal ReloadManifest seketika ke device agar player langsung memunculkan loading progress overlay
        let _ = self.stream_manager.send_command(
            &self.pool,
            crate::modules::distribution::stream::model::PushCommandDto {
                device_id,
                command_type: crate::modules::distribution::stream::model::LiveCommandType::ReloadManifest,
                payload_json: None,
            },
        ).await;

        Ok(Response::new(AssignLayoutToDeviceResponse {
            success: true,
            new_manifest_hash: hash,
        }))
    }
}
