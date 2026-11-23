# Keep line numbers for crash diagnostics
-keepattributes SourceFile,LineNumberTable
-renamesourcefileattribute SourceFile

# WebView @JavascriptInterface (SigmaYtBridge)
-keepattributes JavascriptInterface
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}

# WebRTC JNI (libjingle_peerconnection_so.so)
-keep class org.webrtc.** { *; }
-dontwarn org.webrtc.**

# Protobuf Lite & generated gRPC stubs
-keep class com.google.protobuf.** { *; }
-keepclassmembers class * extends com.google.protobuf.GeneratedMessageLite { *; }
-keep class signage.** { *; }

# gRPC OkHttp transport
-keep class io.grpc.** { *; }
-dontwarn io.grpc.**
-dontwarn okio.**
-dontwarn javax.annotation.**
-dontwarn org.conscrypt.**
-dontwarn org.bouncycastle.**
-dontwarn org.openjsse.**

# Media3 ExoPlayer (HLS / RTSP)
-keep class androidx.media3.** { *; }
-dontwarn androidx.media3.**
