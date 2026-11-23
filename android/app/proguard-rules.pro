# Keep line numbers for crash diagnostics
-keepattributes SourceFile,LineNumberTable
-renamesourcefileattribute SourceFile

# WebView @JavascriptInterface (SigmaYtBridge)
-keepattributes JavascriptInterface
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}

# WebRTC JNI (libjingle_peerconnection_so.so + org.jni_zero)
-keep class org.webrtc.** { *; }
-dontwarn org.webrtc.**
-keep class org.jni_zero.** { *; }
-dontwarn org.jni_zero.**
-keep @org.jni_zero.UsedReflectively class * { *; }
-keepclasseswithmembers class * {
    @org.jni_zero.CalledByNative <methods>;
    @org.jni_zero.AccessedByNative <fields>;
}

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
