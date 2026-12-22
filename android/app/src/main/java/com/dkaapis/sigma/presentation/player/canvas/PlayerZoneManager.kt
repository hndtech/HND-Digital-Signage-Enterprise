package com.dkaapis.sigma.presentation.player.canvas

import android.util.Log
import android.view.Gravity
import android.view.View
import android.widget.FrameLayout
import com.dkaapis.sigma.domain.model.LayerZone
import com.dkaapis.sigma.domain.model.ZoneWidgetType
import com.dkaapis.sigma.presentation.player.canvas.model.ZoneRenderContextPayload
import com.dkaapis.sigma.presentation.renderers.ClockZoneRenderer
import com.dkaapis.sigma.presentation.renderers.AlbumZoneRenderer
import com.dkaapis.sigma.presentation.renderers.ImageZoneRenderer
import com.dkaapis.sigma.presentation.renderers.LiveStreamZoneRenderer
import com.dkaapis.sigma.presentation.renderers.QueueZoneRenderer
import com.dkaapis.sigma.presentation.renderers.VideoZoneRenderer
import com.dkaapis.sigma.presentation.renderers.WebviewZoneRenderer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import signage.distribution.v1.stream.StreamCommon
import androidx.media3.common.util.UnstableApi

/**
 * Orkestrator Zona & Canvas Layout untuk Signage Player:
 * Mengkoordinasikan pembuatan view per zona, rendering media/widget,
 * linimasa playback, dan rilis sumber daya grafis.
 */
@UnstableApi
class PlayerZoneManager {

    private val mediaResolver = ZoneMediaResolver()
    private val widgetFactory = ZoneWidgetRendererFactory()
    private val timelineCoordinator = SignageTimelineCoordinator()

    private val videoRenderers = mutableListOf<VideoZoneRenderer>()
    private val videoRenderersByZone = mutableMapOf<String, VideoZoneRenderer>()
    private val activeVideoZoneIds = mutableSetOf<String>()
    private val clockRenderers = mutableListOf<ClockZoneRenderer>()
    private val albumRenderers = mutableListOf<AlbumZoneRenderer>()
    private val liveStreamRenderers = mutableListOf<LiveStreamZoneRenderer>()
    private val webviewRenderers = mutableListOf<WebviewZoneRenderer>()
    private val queueRenderers = mutableListOf<QueueZoneRenderer>()
    private val staticZoneDiagnostics = mutableListOf<StreamCommon.ZoneDiagnostics>()
    private var timelineJob: Job? = null
    private var playbackPaused = false

    fun renderManifest(
        scope: CoroutineScope,
        payload: ZoneRenderContextPayload
    ) {
        val manifest = payload.manifest
        val canvasLayout = payload.canvasLayout
        val activity = payload.activity

        Log.i(TAG, "renderManifest: layout=${manifest.layoutName}, zones=${manifest.zones.size}, assets=${manifest.requiredAssets.size}")
        release()
        canvasLayout.removeAllViews()

        canvasLayout.virtualWidth = manifest.canvasWidth
        canvasLayout.virtualHeight = manifest.canvasHeight

        val isRotated = canvasLayout.rotation != 0f
        val isQuarterTurn = canvasLayout.rotation == 90f || canvasLayout.rotation == 270f
        val rawW = activity.resources.displayMetrics.widthPixels.toFloat()
        val rawH = activity.resources.displayMetrics.heightPixels.toFloat()
        val targetW = if (isQuarterTurn) rawH else rawW
        val targetH = if (isQuarterTurn) rawW else rawH

        val zoneViewPairs = mutableListOf<Pair<LayerZone, ZoneContainerView>>()
        val initialScaleX = canvasLayout.virtualWidth.takeIf { it > 0 }?.let { targetW / it } ?: 1.0f
        val initialScaleY = canvasLayout.virtualHeight.takeIf { it > 0 }?.let { targetH / it } ?: 1.0f

        val sortedZones = manifest.zones.sortedBy { it.zIndex }
        for ((index, zone) in sortedZones.withIndex()) {
            val zoneView = ZoneContainerView(activity).apply {
                this.scaleFactorX = initialScaleX
                this.scaleFactorY = initialScaleY
                bindZone(zone)
            }
            zoneViewPairs.add(Pair(zone, zoneView))

            val widgetBlock = zone.blocks.find { it.widgetType != ZoneWidgetType.NONE }
            val primaryBlock = widgetBlock ?: zone.blocks.firstOrNull()
            val blockRotation = (((primaryBlock?.rotation ?: 0) % 360) + 360) % 360
            val hasBlockRotation = blockRotation != 0
            val isFullscreenZone = zone.x == 0 &&
                zone.y == 0 &&
                zone.width == manifest.canvasWidth &&
                zone.height == manifest.canvasHeight &&
                zone.borderRadius <= 0
            val forceVncTexture = com.dkaapis.sigma.presentation.player.stream.VncRemoteController.isVncSessionActive
            if (widgetBlock != null) {
                val widgetView = widgetFactory.createWidgetView(
                    activity = activity,
                    parent = zoneView,
                    block = widgetBlock,
                    onClockCreated = { clockRenderers.add(it) },
                    onAlbumCreated = { albumRenderers.add(it) },
                    onLiveStreamCreated = { liveStreamRenderers.add(it) },
                    albumSlides = if (widgetBlock.widgetType == ZoneWidgetType.ALBUM) {
                        mediaResolver.resolveAlbum(widgetBlock, payload.storageRepo)
                    } else {
                        emptyList()
                    },
                    onQueueCreated = { renderer, qId, json ->
                        queueRenderers.add(renderer)
                        payload.onQueueReady(renderer, qId, json)
                    },
                    onDuckingChanged = payload.onDuckingChanged,
                    onQueueTapNext = payload.onQueueTapNext,
                    useTextureViewForLiveStream = !isFullscreenZone || isRotated || hasBlockRotation || forceVncTexture,
                    onWebviewCreated = { webviewRenderers.add(it) }
                )
                widgetView?.let {
                    attachRotatedView(zoneView, it, blockRotation)
                    if (widgetBlock.widgetType != ZoneWidgetType.LIVESTREAM) {
                        val kind = when (widgetBlock.widgetType) {
                            ZoneWidgetType.QUEUE -> "QUEUE"
                            ZoneWidgetType.ALBUM -> "IMAGE"
                            else -> "OTHER"
                        }
                        staticZoneDiagnostics.add(
                            StreamCommon.ZoneDiagnostics.newBuilder()
                                .setZoneId(zone.id)
                                .setKind(kind)
                                .setMediaName(zone.name)
                                .setState("PLAYING")
                                .build()
                        )
                    }
                }
            } else {
                val (videoItems, firstImageFile) = mediaResolver.resolveMedia(zone, manifest, payload.storageRepo)
                if (videoItems.isNotEmpty()) {
                    val renderer = VideoZoneRenderer(activity, zone.name.ifEmpty { "Zone ${videoRenderers.size + 1}" })
                    videoRenderers.add(renderer)
                    videoRenderersByZone[zone.id] = renderer
                    // Use TextureView whenever a video zone is cropped/inset/rounded or shares canvas with other zones
                    // so ZoneContainerView clipping prevents RESIZE_MODE_ZOOM overflow from covering neighboring zones.
                    val useTextureView = !isFullscreenZone || isRotated || hasBlockRotation || forceVncTexture
                    val view = renderer.createPlaylistView(
                        parent = zoneView,
                        playlist = videoItems,
                        startWhenReady = false,
                        useTextureView = useTextureView
                    )
                    attachRotatedView(zoneView, view, blockRotation)
                } else if (firstImageFile != null) {
                    val renderer = ImageZoneRenderer(activity)
                    val view = renderer.createView(zoneView, firstImageFile)
                    attachRotatedView(zoneView, view, blockRotation)
                    staticZoneDiagnostics.add(
                        StreamCommon.ZoneDiagnostics.newBuilder()
                            .setZoneId(zone.id)
                            .setMediaId(zone.blocks.firstOrNull()?.mediaItemId.orEmpty())
                            .setKind("IMAGE")
                            .setMediaName(firstImageFile.name)
                            .setState("PLAYING")
                            .setTransport("FILE")
                            .build()
                    )
                }
            }

            canvasLayout.addView(zoneView)

            // Transisi halus masuk dari zoom out ke posisi zona masing-masing diiringi opasitas bertahap
            val targetAlpha = zone.opacity.coerceIn(0.0f, 1.0f)
            zoneView.animateEntrance(
                delayMs = (index * 140L).coerceAtMost(600L),
                targetAlpha = targetAlpha
            )
        }

        val layoutDuration = manifest.zones.flatMap { it.blocks }.maxOfOrNull {
            it.startTimeSeconds + it.durationSeconds
        }?.coerceAtLeast(1) ?: 10

        timelineJob = timelineCoordinator.startTimeline(scope, layoutDuration, zoneViewPairs) { zoneId, isActive ->
            val renderer = videoRenderersByZone[zoneId] ?: return@startTimeline
            if (isActive) activeVideoZoneIds.add(zoneId) else activeVideoZoneIds.remove(zoneId)
            if (isActive && !playbackPaused) renderer.resume() else renderer.pause()
        }
    }

    fun setDuckedVolume(isDucked: Boolean) {
        videoRenderers.forEach { it.setDuckedVolume(isDucked) }
        liveStreamRenderers.forEach { it.setDuckedVolume(isDucked) }
    }

    fun pausePlayback() {
        playbackPaused = true
        videoRenderers.forEach { it.pause() }
        albumRenderers.forEach { it.pause() }
        liveStreamRenderers.forEach { it.pause() }
    }

    fun resumePlayback() {
        playbackPaused = false
        activeVideoZoneIds.forEach { zoneId -> videoRenderersByZone[zoneId]?.resume() }
        albumRenderers.forEach { it.resume() }
        liveStreamRenderers.forEach { it.resume() }
    }

    fun getVideoRenderers(): List<VideoZoneRenderer> = videoRenderers.toList()

    fun getLiveRenderers(): List<LiveStreamZoneRenderer> = liveStreamRenderers.toList()

    fun getStaticZoneDiagnostics(): List<StreamCommon.ZoneDiagnostics> = staticZoneDiagnostics.toList()

    fun release() {
        timelineJob?.cancel()
        timelineJob = null
        videoRenderers.forEach { it.release() }
        videoRenderers.clear()
        videoRenderersByZone.clear()
        activeVideoZoneIds.clear()
        playbackPaused = false
        clockRenderers.forEach { it.release() }
        clockRenderers.clear()
        albumRenderers.forEach { it.release() }
        albumRenderers.clear()
        liveStreamRenderers.forEach { it.release() }
        liveStreamRenderers.clear()
        webviewRenderers.forEach { it.release() }
        webviewRenderers.clear()
        queueRenderers.forEach { it.release() }
        queueRenderers.clear()
        staticZoneDiagnostics.clear()
    }

    private fun attachRotatedView(zoneView: ZoneContainerView, view: View, rotationDeg: Int) {
        val normalized = ((rotationDeg % 360) + 360) % 360
        if (normalized == 0) {
            zoneView.addView(view)
            return
        }
        view.rotation = normalized.toFloat()
        if (normalized == 90 || normalized == 270) {
            zoneView.addView(view, FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
                Gravity.CENTER
            ))
            zoneView.addOnLayoutChangeListener { _, left, top, right, bottom, _, _, _, _ ->
                val zoneW = right - left
                val zoneH = bottom - top
                if (zoneW > 0 && zoneH > 0) {
                    val lp = view.layoutParams
                    if (lp.width != zoneH || lp.height != zoneW) {
                        view.layoutParams = FrameLayout.LayoutParams(zoneH, zoneW, Gravity.CENTER)
                    }
                }
            }
        } else {
            zoneView.addView(view)
        }
    }

    companion object {
        private const val TAG = "PlayerZoneManager"
    }
}
