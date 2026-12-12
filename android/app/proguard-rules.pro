# JNA and the generated bindings find each other by name at run time.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keep class io.github.daryl_st.recto.core.** { *; }
-dontwarn java.awt.**
