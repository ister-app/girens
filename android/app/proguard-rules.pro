# The core is reached through JNA, which finds classes, fields and
# methods by their names: the bindings and JNA itself stay as they are.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keep class nl.g4d.girens.core.** { *; }
-dontwarn java.awt.**

# The player is called back from its library by name.
-keepclasseswithmembers class * { native <methods>; }
