# JNA finds the UniFFI bindings' native methods and structures by reflection,
# so neither may be renamed or removed.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keep class com.freshbreweddesign.neonstrider.core.** { *; }
-dontwarn java.awt.**
