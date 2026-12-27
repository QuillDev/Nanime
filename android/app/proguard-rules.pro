# kotlinx.serialization keeps generated serializers via its bundled rules.
-keepattributes *Annotation*, InnerClasses

# Native entry points and callbacks use the view's Java names.
-keep class moe.quill.nativeui.BloodView { *; }
