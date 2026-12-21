package com.dkaapis.sigma.presentation.renderers

import android.content.Context
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageView
import coil.load
import com.dkaapis.sigma.presentation.util.DeviceCapabilityHelper
import java.io.File

class ImageZoneRenderer(
    private val context: Context
) {
    fun createView(parent: ViewGroup, imageFile: File): ImageView {
        return ImageView(context).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
            scaleType = ImageView.ScaleType.CENTER_CROP
            load(imageFile) {
                crossfade(300)
                if (DeviceCapabilityHelper.isLowSpecDevice(context)) allowRgb565(true)
            }
        }
    }
}
