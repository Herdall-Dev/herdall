# Herdall Android R8 / ProGuard Rules

# Preserve Kotlinx Serialization generated serializers & companion descriptors
-keepattributes *Annotation*, InnerClasses
-dontnote kotlinx.serialization.AnnotationsKt

-keepclassmembers class kotlinx.serialization.json.** {
    *** Companion;
}
-keepclasseswithmembers class kotlinx.serialization.json.** {
    kotlinx.serialization.KSerializer serializer(...);
}

-keep,includedescriptorclasses class dev.herdall.shared.**$$serializer { *; }
-keepclassmembers class dev.herdall.shared.** {
    *** Companion;
}
-keepclasseswithmembers class dev.herdall.shared.** {
    kotlinx.serialization.KSerializer serializer(...);
}

# Line numbers for crash reports; the mapping file turns them back into the real ones.
-keepattributes SourceFile,LineNumberTable
-renamesourcefileattribute SourceFile

# Optional OkHttp / Ktor / Coroutines platform-specific references not bundled on Android
-dontwarn org.conscrypt.**
-dontwarn org.bouncycastle.**
-dontwarn org.openjsse.**
-dontwarn javax.annotation.**
-dontwarn java.lang.invoke.StringConcatFactory
-dontwarn io.ktor.utils.io.**
