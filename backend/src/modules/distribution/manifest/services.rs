use super::model::{
    CompiledManifestDto, DevicePowerScheduleDto, ManifestAssetDto, ManifestSyncResponseDto,
};
use super::repositories::ManifestRepository;
use crate::common::AppError;
use crate::db::DbPool;
use crate::modules::distribution::canary::services::CanaryService;
use crate::modules::hardware::device::repositories::DeviceRepository;
use crate::modules::hardware::display_group::repositories::DisplayGroupRepository;
use crate::modules::studio::layer::layer::model::LayerWithBlocksDto;
use crate::modules::studio::layout::repositories::LayoutRepository;
use crate::modules::studio::media::repositories::MediaRepository;
use crate::modules::studio::playlist::services::PlaylistService;
use crate::modules::studio::schedule::repositories::ScheduleRepository;
use chrono::{Datelike, Utc};
use chrono_tz::Tz;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use uuid::Uuid;

fn assigned_snapshot_response(
    snapshot: &serde_json::Value,
    client_hash: Option<&str>,
) -> Result<ManifestSyncResponseDto, AppError> {
    let manifest: CompiledManifestDto = serde_json::from_value(snapshot.clone())
        .map_err(|e| AppError::Internal(format!("Invalid assigned manifest snapshot: {e}")))?;
    if client_hash == Some(manifest.version_hash.as_str()) {
        return Ok(ManifestSyncResponseDto {
            is_up_to_date: true,
            manifest: None,
        });
    }
    Ok(ManifestSyncResponseDto {
        is_up_to_date: false,
        manifest: Some(manifest),
    })
}

fn latest_assigned_schedule(
    device_schedule_id: Option<Uuid>,
    device_assigned_at: Option<chrono::DateTime<Utc>>,
    group_schedule_id: Option<Uuid>,
    group_assigned_at: Option<chrono::DateTime<Utc>>,
) -> Option<Uuid> {
    match (device_schedule_id, group_schedule_id) {
        (Some(device_id), Some(group_id)) => {
            if group_assigned_at > device_assigned_at {
                Some(group_id)
            } else {
                Some(device_id)
            }
        }
        (Some(device_id), None) => Some(device_id),
        (None, Some(group_id)) => Some(group_id),
        (None, None) => None,
    }
}

pub struct ManifestService;

impl ManifestService {
    async fn queue_config_fingerprint(
        pool: &DbPool,
        queue_id: Uuid,
    ) -> Result<Option<String>, AppError> {
        let config: Option<serde_json::Value> = sqlx::query_scalar(
            r#"
            SELECT jsonb_build_object(
                'display', to_jsonb(d) - ARRAY['current_sequence', 'created_at', 'updated_at'],
                'items', COALESCE((
                    SELECT jsonb_agg(to_jsonb(i) - ARRAY['created_at', 'updated_at'] ORDER BY i.z_index, i.id)
                    FROM components_queue_layout_items i
                    WHERE i.queue_display_id = d.id
                ), '[]'::jsonb),
                'counters', COALESCE((
                    SELECT jsonb_agg(to_jsonb(c) - ARRAY[
                        'current_ticket_number', 'last_called_at', 'status', 'status_note', 'created_at', 'updated_at'
                    ] ORDER BY c.counter_number, c.id)
                    FROM components_queue_counters c
                    WHERE c.queue_display_id = d.id
                ), '[]'::jsonb),
                'audios', COALESCE((
                    SELECT jsonb_agg(to_jsonb(a) - ARRAY['created_at', 'updated_at'] ORDER BY a.id)
                    FROM components_queue_audios a
                    WHERE a.queue_display_id = d.id
                ), '[]'::jsonb)
            )
            FROM components_queue_displays d
            WHERE d.id = $1
            "#,
        )
        .bind(queue_id)
        .fetch_optional(pool)
        .await?;

        Ok(config.map(|value| value.to_string()))
    }

    async fn clock_config_fingerprint(
        pool: &DbPool,
        clock_id: Uuid,
    ) -> Result<Option<String>, AppError> {
        let config: Option<serde_json::Value> = sqlx::query_scalar(
            "SELECT to_jsonb(c) - ARRAY['created_at', 'updated_at'] FROM components_clocks c WHERE c.id = $1",
        )
        .bind(clock_id)
        .fetch_optional(pool)
        .await?;

        Ok(config.map(|value| value.to_string()))
    }

    async fn ticker_config_fingerprint(
        pool: &DbPool,
        ticker_id: Uuid,
    ) -> Result<Option<String>, AppError> {
        let config: Option<serde_json::Value> = sqlx::query_scalar(
            "SELECT to_jsonb(t) - ARRAY['created_at', 'updated_at'] FROM components_tickers t WHERE t.id = $1",
        )
        .bind(ticker_id)
        .fetch_optional(pool)
        .await?;

        Ok(config.map(|value| value.to_string()))
    }

    pub async fn collect_layout_assets(
        pool: &DbPool,
        layout_id: Uuid,
        required_assets_map: &mut HashMap<Uuid, ManifestAssetDto>,
    ) -> Result<(), AppError> {
        let zones = LayoutRepository::get_layers_by_layout_id(pool, layout_id).await?;
        for dto_zone in zones {
            for block in dto_zone.blocks {
                if let Some(pl_id) = block.block.playlist_id {
                    if let Ok(pl) = PlaylistService::get_playlist_by_id(pool, pl_id).await {
                        for item in &pl.items {
                            if !required_assets_map.contains_key(&item.media_item_id) {
                                let (sha256, size_bytes, orig_name) =
                                    match MediaRepository::find_by_id(pool, item.media_item_id).await {
                                        Ok(Some(media)) => (
                                            media.sha256_hash,
                                            media.file_size_bytes,
                                            media.original_filename,
                                        ),
                                        _ => ("".to_string(), 0, item.media_name.clone()),
                                    };
                                required_assets_map.insert(
                                    item.media_item_id,
                                    ManifestAssetDto {
                                        media_id: item.media_item_id,
                                        name: item.media_name.clone(),
                                        url: item.media_url.clone(),
                                        sha256_hash: sha256,
                                        file_size_bytes: size_bytes,
                                        local_filename: format!("{}_{}", item.media_item_id, orig_name),
                                        media_type: item.media_type.clone(),
                                    },
                                );
                            }
                        }
                    }
                } else if let Some(media_id) = block.block.media_item_id {
                    if let Ok(Some(media)) = MediaRepository::find_by_id(pool, media_id).await {
                        if !required_assets_map.contains_key(&media_id) {
                            required_assets_map.insert(
                                media_id,
                                ManifestAssetDto {
                                    media_id,
                                    name: media.name.clone(),
                                    url: media.public_url.clone(),
                                    sha256_hash: media.sha256_hash.clone(),
                                    file_size_bytes: media.file_size_bytes,
                                    local_filename: format!("{}_{}", media.id, media.original_filename),
                                    media_type: media.media_type.clone(),
                                },
                            );
                        }
                    }
                } else if let Some(album_id) = block.block.album_id {
                    if let Ok(photos) = sqlx::query_as::<_, (Uuid,)>(
                        "SELECT media_item_id FROM components_album_photos WHERE album_id = $1 ORDER BY order_index ASC"
                    )
                    .bind(album_id)
                    .fetch_all(pool)
                    .await {
                        for p in photos {
                            let media_id = p.0;
                            if !required_assets_map.contains_key(&media_id) {
                                if let Ok(Some(media)) = MediaRepository::find_by_id(pool, media_id).await {
                                    required_assets_map.insert(
                                        media_id,
                                        ManifestAssetDto {
                                            media_id,
                                            name: media.name.clone(),
                                            url: media.public_url.clone(),
                                            sha256_hash: media.sha256_hash.clone(),
                                            file_size_bytes: media.file_size_bytes,
                                            local_filename: format!("{}_{}", media.id, media.original_filename),
                                            media_type: media.media_type.clone(),
                                        },
                                    );
                                }
                            }
                        }
                    }
                } else if let Some(queue_id) = block.block.queue_id {
                    if let Ok(audios) = sqlx::query_as::<_, (Option<Uuid>,)>(
                        "SELECT media_item_id FROM components_queue_audios WHERE queue_display_id = $1 AND audio_type = 'media_item' AND is_active = true AND media_item_id IS NOT NULL"
                    )
                    .bind(queue_id)
                    .fetch_all(pool)
                    .await {
                        for a in audios {
                            if let Some(m_id) = a.0 {
                                if !required_assets_map.contains_key(&m_id) {
                                    if let Ok(Some(media)) = MediaRepository::find_by_id(pool, m_id).await {
                                        required_assets_map.insert(
                                            m_id,
                                            ManifestAssetDto {
                                                media_id: m_id,
                                                name: media.name.clone(),
                                                url: media.public_url.clone(),
                                                sha256_hash: media.sha256_hash.clone(),
                                                file_size_bytes: media.file_size_bytes,
                                                local_filename: format!("{}_{}", media.id, media.original_filename),
                                                media_type: media.media_type.clone(),
                                            },
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub async fn get_manifest_for_device(
        pool: &DbPool,
        device_id: Uuid,
        client_hash: Option<String>,
        force_rebuild: bool,
    ) -> Result<ManifestSyncResponseDto, AppError> {
        let device = DeviceRepository::find_by_id(pool, device_id)
            .await?
            .ok_or_else(|| AppError::NotFound("Device not found".into()))?;

        let mut active_layout_id = device.current_layout_id;
        let mut active_schedule_id = device.schedule_id;
        let mut scheduled_version_hash: Option<String> = None;
        let mut upcoming_layout_ids: Vec<Uuid> = Vec::new();

        // Display Group Fallback
        if let Some(group_id) = device.display_group_id {
            if let Ok(Some(group)) = DisplayGroupRepository::find_by_id(pool, group_id, device.corporation_id).await {
                if active_layout_id.is_none() {
                    active_layout_id = group.default_layout_id;
                }
                active_schedule_id = latest_assigned_schedule(
                    device.schedule_id,
                    device.schedule_assigned_at,
                    group.schedule_id,
                    group.schedule_assigned_at,
                );
            }
        }

        // Schedule Evaluation (Priority first, then latest recency)
        if let Some(schedule_id) = active_schedule_id {
            if let Ok(Some(schedule_with_events)) =
                ScheduleRepository::find_by_id(pool, schedule_id).await
            {
                let tz: Tz = device.timezone.parse().unwrap_or(chrono_tz::UTC);
                let now_local = Utc::now().with_timezone(&tz);
                let now_date = now_local.date_naive();
                let current_time = now_local.time();
                let current_day = now_local.weekday().number_from_monday().to_string(); // 1 = Monday, 7 = Sunday

                let mut best_match: Option<(i32, chrono::DateTime<Utc>, Uuid, Option<String>)> =
                    None;

                for event in &schedule_with_events.events {
                    let is_date_match = match (event.start_date, event.end_date) {
                        (Some(s), Some(e)) => now_date >= s && now_date <= e,
                        (Some(s), None) => now_date >= s,
                        (None, Some(e)) => now_date <= e,
                        (None, None) => true,
                    };

                    let is_time_match = if event.start_time <= event.end_time {
                        event.start_time <= current_time && event.end_time >= current_time
                    } else {
                        // Overnight window (e.g. 22:00 to 04:00)
                        current_time >= event.start_time || current_time <= event.end_time
                    };

                    if is_date_match && is_time_match {
                        let days: Vec<&str> = event.days_of_week.split(',').collect();
                        if days.contains(&current_day.as_str()) {
                            let is_better = match &best_match {
                                None => true,
                                Some((best_priority, best_created, _, _)) => {
                                    event.priority > *best_priority
                                        || (event.priority == *best_priority
                                            && event.created_at > *best_created)
                                }
                            };
                            if is_better {
                                best_match = Some((
                                    event.priority,
                                    event.created_at,
                                    event.layout_id,
                                    event.version_hash.clone(),
                                ));
                            }
                        }
                    }
                }

                // If a schedule is assigned, it strictly governs active content and version
                active_layout_id = best_match.as_ref().map(|(_, _, layout_id, _)| *layout_id);
                scheduled_version_hash = best_match.and_then(|(_, _, _, vh)| vh);

                // Kumpulkan juga seluruh upcoming layouts dalam jadwal yang belum kedaluwarsa untuk pre-download
                let mut schedule_upcoming_layouts = Vec::new();
                for event in &schedule_with_events.events {
                    let is_not_expired = match event.end_date {
                        Some(e) => now_date <= e,
                        None => true,
                    };
                    if is_not_expired {
                        schedule_upcoming_layouts.push(event.layout_id);
                    }
                }
                upcoming_layout_ids = schedule_upcoming_layouts;
            }
        }

        // If scheduled_version_hash is set and matches client_hash, the device is already playing
        // the pushed scheduled version. Draft saves in Studio Designer MUST NOT trigger a sync!
        // Namun jika force_rebuild = true (misal saat pre-download jadwal atau refresh eksplisit), lanjutkan pembuatan manifest.
        if !force_rebuild {
            if let Some(sh) = &scheduled_version_hash {
                if let Some(client_h) = &client_hash {
                    if client_h == sh {
                        return Ok(ManifestSyncResponseDto {
                            is_up_to_date: true,
                            manifest: None,
                        });
                    }
                }
            }
        } else if !force_rebuild && active_schedule_id.is_none() {
            if let Some(snapshot) = &device.assigned_layout_manifest {
                return assigned_snapshot_response(snapshot, client_hash.as_deref());
            }
            if let Some(published_hash) = &device.assigned_layout_version_hash {
                if client_hash.as_deref() != Some(published_hash) {
                    tracing::warn!(
                        device_id = %device_id,
                        "Assigned manifest snapshot is unavailable; refusing to send unsnapshotted draft"
                    );
                }
                return Ok(ManifestSyncResponseDto {
                    is_up_to_date: true,
                    manifest: None,
                });
            }
            if let Some(client_hash) = client_hash.as_deref() {
                ManifestRepository::save_assigned_layout_version_hash(pool, device_id, client_hash)
                    .await?;
                return Ok(ManifestSyncResponseDto {
                    is_up_to_date: true,
                    manifest: None,
                });
            }
        }

        let base_layout_id = match active_layout_id {
            Some(id) => id,
            None => {
                // Di luar jam tayang jadwal atau belum ada jadwal aktif: Jangan push layout
                return Ok(ManifestSyncResponseDto {
                    is_up_to_date: true,
                    manifest: None,
                });
            }
        };

        // Evaluate Canary gradual rollout
        let canary_res =
            CanaryService::evaluate_canary(pool, device.id, device.canary_group_id, base_layout_id)
                .await?;

        let effective_layout_id = canary_res.effective_layout_id;

        // Fetch Layout
        let layout = LayoutRepository::find_by_id(pool, effective_layout_id)
            .await?
            .ok_or_else(|| AppError::NotFound("Layout not found".into()))?;

        let zones = LayoutRepository::get_layers_by_layout_id(pool, effective_layout_id).await?;

        let mut enriched_zones = Vec::new();
        let mut required_assets_map: HashMap<Uuid, ManifestAssetDto> = HashMap::new();

        for dto_zone in zones {
            let mut mapped_blocks = Vec::new();
            for block in dto_zone.blocks {
                if let Some(pl_id) = block.block.playlist_id {
                    if let Ok(pl) = PlaylistService::get_playlist_by_id(pool, pl_id).await {
                        for item in &pl.items {
                            if !required_assets_map.contains_key(&item.media_item_id) {
                                let (sha256, size_bytes, orig_name) =
                                    match MediaRepository::find_by_id(pool, item.media_item_id)
                                        .await
                                    {
                                        Ok(Some(media)) => (
                                            media.sha256_hash,
                                            media.file_size_bytes,
                                            media.original_filename,
                                        ),
                                        _ => ("".to_string(), 0, item.media_name.clone()),
                                    };
                                required_assets_map.insert(
                                    item.media_item_id,
                                    ManifestAssetDto {
                                        media_id: item.media_item_id,
                                        name: item.media_name.clone(),
                                        url: item.media_url.clone(),
                                        sha256_hash: sha256,
                                        file_size_bytes: size_bytes,
                                        local_filename: format!(
                                            "{}_{}",
                                            item.media_item_id, orig_name
                                        ),
                                        media_type: item.media_type.clone(),
                                    },
                                );
                            }
                        }
                        mapped_blocks.push(
                            crate::modules::studio::layer::layer::model::LayerBlockDto {
                                block: block.block.clone(),
                                item_overrides: block.item_overrides.clone(),
                                playlist: Some(pl),
                            },
                        );
                    }
                } else if let Some(media_id) = block.block.media_item_id {
                    if let Ok(Some(media)) = MediaRepository::find_by_id(pool, media_id).await {
                        if !required_assets_map.contains_key(&media_id) {
                            required_assets_map.insert(
                                media_id,
                                ManifestAssetDto {
                                    media_id,
                                    name: media.name.clone(),
                                    url: media.public_url.clone(),
                                    sha256_hash: media.sha256_hash.clone(),
                                    file_size_bytes: media.file_size_bytes,
                                    local_filename: format!(
                                        "{}_{}",
                                        media.id, media.original_filename
                                    ),
                                    media_type: media.media_type.clone(),
                                },
                            );
                        }
                        mapped_blocks.push(
                            crate::modules::studio::layer::layer::model::LayerBlockDto {
                                block: block.block.clone(),
                                item_overrides: block.item_overrides.clone(),
                                playlist: None,
                            },
                        );
                    }
                } else if let Some(album_id) = block.block.album_id {
                    // Enrich album photo assets for offline-first player caching
                    if let Ok(photos) = sqlx::query_as::<_, (Uuid,)>(
                        "SELECT media_item_id FROM components_album_photos WHERE album_id = $1 ORDER BY order_index ASC"
                    )
                    .bind(album_id)
                    .fetch_all(pool)
                    .await {
                        for p in photos {
                            let media_id = p.0;
                            if !required_assets_map.contains_key(&media_id) {
                                if let Ok(Some(media)) = MediaRepository::find_by_id(pool, media_id).await {
                                    required_assets_map.insert(
                                        media_id,
                                        ManifestAssetDto {
                                            media_id,
                                            name: media.name.clone(),
                                            url: media.public_url.clone(),
                                            sha256_hash: media.sha256_hash.clone(),
                                            file_size_bytes: media.file_size_bytes,
                                            local_filename: format!("{}_{}", media.id, media.original_filename),
                                            media_type: media.media_type.clone(),
                                        },
                                    );
                                }
                            }
                        }
                    }
                    mapped_blocks.push(
                        crate::modules::studio::layer::layer::model::LayerBlockDto {
                            block: block.block.clone(),
                            item_overrides: block.item_overrides.clone(),
                            playlist: None,
                        },
                    );
                } else if let Some(queue_id) = block.block.queue_id {
                    // Enrich custom chime audio assets from components_queue_audios for offline-first player caching
                    if let Ok(audios) = sqlx::query_as::<_, (Option<Uuid>,)>(
                        "SELECT media_item_id FROM components_queue_audios WHERE queue_display_id = $1 AND audio_type = 'media_item' AND is_active = true AND media_item_id IS NOT NULL"
                    )
                    .bind(queue_id)
                    .fetch_all(pool)
                    .await {
                        for a in audios {
                            if let Some(m_id) = a.0 {
                                if !required_assets_map.contains_key(&m_id) {
                                    if let Ok(Some(media)) = MediaRepository::find_by_id(pool, m_id).await {
                                        required_assets_map.insert(
                                            m_id,
                                            ManifestAssetDto {
                                                media_id: m_id,
                                                name: media.name.clone(),
                                                url: media.public_url.clone(),
                                                sha256_hash: media.sha256_hash.clone(),
                                                file_size_bytes: media.file_size_bytes,
                                                local_filename: format!("{}_{}", media.id, media.original_filename),
                                                media_type: media.media_type.clone(),
                                            },
                                        );
                                    }
                                }
                            }
                        }
                    }
                    mapped_blocks.push(
                        crate::modules::studio::layer::layer::model::LayerBlockDto {
                            block: block.block.clone(),
                            item_overrides: block.item_overrides.clone(),
                            playlist: None,
                        },
                    );
                } else {
                    // Studio Component Widgets (Clock, Ticker, WebView)
                    mapped_blocks.push(
                        crate::modules::studio::layer::layer::model::LayerBlockDto {
                            block: block.block.clone(),
                            item_overrides: block.item_overrides.clone(),
                            playlist: None,
                        },
                    );
                }
            }

            enriched_zones.push(LayerWithBlocksDto {
                layer: dto_zone.layer.clone(),
                blocks: mapped_blocks,
            });
        }

        // Pre-fetch aset untuk upcoming layout lain dalam rundown agar diunduh sebelum jam tayangnya tiba
        for upcoming_id in upcoming_layout_ids {
            if upcoming_id != effective_layout_id {
                let _ = Self::collect_layout_assets(pool, upcoming_id, &mut required_assets_map).await;
            }
        }

        let total_size: i64 = required_assets_map
            .values()
            .map(|a| a.file_size_bytes)
            .sum();
        let mut assets_vec: Vec<ManifestAssetDto> = required_assets_map.into_values().collect();
        // Deterministic asset ordering by media_id to guarantee identical version_hash
        assets_vec.sort_by(|a, b| a.media_id.cmp(&b.media_id));

        // Compute checksum of the entire manifest structure (visuals, layers, blocks, and assets)
        let mut hasher = Sha256::new();
        hasher.update(
            format!(
                "{}:{}:{}:{}:{}:{}",
                effective_layout_id,
                layout.background_color.as_deref().unwrap_or("#000000"),
                layout.background_image_url.as_deref().unwrap_or(""),
                layout.canvas_width,
                layout.canvas_height,
                enriched_zones.len()
            )
            .as_bytes(),
        );

        for z in &enriched_zones {
            hasher.update(
                format!(
                    "{}:{}:{}:{}:{}:{}",
                    z.layer.id,
                    z.layer.x,
                    z.layer.y,
                    z.layer.width,
                    z.layer.height,
                    z.layer.z_index
                )
                .as_bytes(),
            );
            for b in &z.blocks {
                hasher.update(
                    format!(
                        "{}:{}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{}:{}:{}",
                        b.block.id,
                        b.block.duration_seconds,
                        b.block.media_item_id,
                        b.block.playlist_id,
                        b.block.queue_id,
                        b.block.ticker_id,
                        b.block.clock_id,
                        b.block.webview_id,
                        b.block.album_id,
                        b.block.live_stream_id,
                        b.block.order_index,
                        b.block.is_muted,
                        b.block.volume_level
                    )
                    .as_bytes(),
                );
                if let Some(queue_id) = b.block.queue_id {
                    if let Some(config) = Self::queue_config_fingerprint(pool, queue_id).await? {
                        hasher.update(config.as_bytes());
                    }
                }
                if let Some(clock_id) = b.block.clock_id {
                    hasher.update(b"clock-renderer-v6");
                    if let Some(config) = Self::clock_config_fingerprint(pool, clock_id).await? {
                        hasher.update(config.as_bytes());
                    }
                }
                if let Some(ticker_id) = b.block.ticker_id {
                    if let Some(config) = Self::ticker_config_fingerprint(pool, ticker_id).await? {
                        hasher.update(config.as_bytes());
                    }
                }
            }
        }
        for a in &assets_vec {
            hasher.update(format!("{}:{}", a.media_id, a.sha256_hash).as_bytes());
        }
        hasher.update(
            format!(
                "{}:{:?}:{:?}",
                device.power_schedule_enabled, device.sleep_time, device.wake_time
            )
            .as_bytes(),
        );

        let version_hash = if let Some(sh) = &scheduled_version_hash {
            sh.clone()
        } else {
            hex::encode(hasher.finalize())
        };

        if let Some(client_h) = client_hash {
            if client_h == version_hash {
                return Ok(ManifestSyncResponseDto {
                    is_up_to_date: true,
                    manifest: None,
                });
            }
        }

        let power_schedule = if device.power_schedule_enabled {
            match (device.sleep_time, device.wake_time) {
                (Some(s), Some(w)) => Some(DevicePowerScheduleDto {
                    enabled: true,
                    sleep_time: s.format("%H:%M:%S").to_string(),
                    wake_time: w.format("%H:%M:%S").to_string(),
                }),
                _ => None,
            }
        } else {
            None
        };

        let compiled = CompiledManifestDto {
            manifest_id: Uuid::new_v4(),
            device_id,
            version_hash,
            generated_at: Utc::now().to_rfc3339(),
            layout_id: layout.id,
            layout_name: layout.name,
            canvas_width: layout.canvas_width,
            canvas_height: layout.canvas_height,
            orientation: layout.orientation_id.map(|o| o.to_string()).unwrap_or_default(),
            background_color: layout.background_color.unwrap_or_else(|| "#000000".to_string()),
            background_image_url: layout.background_image_url,
            resolution_id: layout.resolution_id,
            layers: enriched_zones,
            required_assets: assets_vec,
            total_download_size_bytes: total_size,
            is_canary: canary_res.is_in_canary,
            power_schedule,
        };

        if !force_rebuild
            && active_schedule_id.is_none()
            && device.current_layout_id == Some(compiled.layout_id)
        {
            ManifestRepository::save_assigned_layout_manifest(
                pool,
                device_id,
                &compiled.version_hash,
                serde_json::to_value(&compiled).map_err(|e| {
                    AppError::Internal(format!("Failed to serialize assigned manifest: {e}"))
                })?,
            )
            .await?;
        }

        Ok(ManifestSyncResponseDto {
            is_up_to_date: false,
            manifest: Some(compiled),
        })
    }

    pub async fn assign_layout(
        pool: &DbPool,
        device_id: Uuid,
        layout_id: Uuid,
    ) -> Result<(), AppError> {
        ManifestRepository::assign_layout_to_device(pool, device_id, layout_id).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{assigned_snapshot_response, latest_assigned_schedule};
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    #[test]
    fn latest_assignment_wins_and_device_wins_ties() {
        let device_id = Uuid::new_v4();
        let group_id = Uuid::new_v4();
        let earlier = Utc.timestamp_opt(1_000, 0).unwrap();
        let later = Utc.timestamp_opt(2_000, 0).unwrap();

        assert_eq!(
            latest_assigned_schedule(Some(device_id), Some(earlier), Some(group_id), Some(later)),
            Some(group_id)
        );
        assert_eq!(
            latest_assigned_schedule(Some(device_id), Some(later), Some(group_id), Some(earlier)),
            Some(device_id)
        );
        assert_eq!(
            latest_assigned_schedule(Some(device_id), Some(later), Some(group_id), Some(later)),
            Some(device_id)
        );
    }

    #[test]
    fn assigned_manifest_stays_pinned_until_reassignment() {
        let version_hash = "published-version";
        let snapshot = serde_json::json!({
            "manifest_id": Uuid::new_v4(),
            "device_id": Uuid::new_v4(),
            "version_hash": version_hash,
            "generated_at": "2026-11-11T00:00:00Z",
            "layout_id": Uuid::new_v4(),
            "layout_name": "Published",
            "canvas_width": 1920,
            "canvas_height": 1080,
            "orientation": "landscape",
            "background_color": "#000000",
            "background_image_url": null,
            "resolution_id": null,
            "layers": [],
            "required_assets": [],
            "total_download_size_bytes": 0,
            "is_canary": false,
            "power_schedule": null
        });

        let current = assigned_snapshot_response(&snapshot, Some(version_hash)).unwrap();
        assert!(current.is_up_to_date);
        assert!(current.manifest.is_none());

        let stale = assigned_snapshot_response(&snapshot, Some("older-version")).unwrap();
        assert!(!stale.is_up_to_date);
        assert_eq!(stale.manifest.unwrap().version_hash, version_hash);
    }
}
