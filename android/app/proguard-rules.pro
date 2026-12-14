# kotlinx.serialization keeps generated serializers via its bundled rules.
-keepattributes *Annotation*, InnerClasses

# Rune's Rust side invokes dev.rune.** classes and callbacks via JNI.
-keep class dev.rune.** { *; }
-dontwarn org.jetbrains.annotations.**

# clients/src/android.rs dispatches JSON commands back to MainActivity.command(String).
-keepclassmembers class dev.nanime.android.shell.MainActivity {
    public void command(java.lang.String);
}
