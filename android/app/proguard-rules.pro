# Keep the app and core classes whole. R8 still
# removes what the libraries (Compose, Material icons, coroutines, libsu)
# carry but the app never uses, which is most of the APK size.
-keep class com.garlictransfer.** { *; }
-keepattributes *Annotation*, Signature, InnerClasses, EnclosingMethod, SourceFile, LineNumberTable
-dontwarn org.bouncycastle.**
-dontwarn org.conscrypt.**
-dontwarn org.openjsse.**
