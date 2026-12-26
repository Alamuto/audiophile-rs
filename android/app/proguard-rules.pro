# R7.14: R8 no release. O que o R8 não vê sozinho:

# UniFFI fala com o Rust por JNA: as estruturas e callbacks são achados por reflexão.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keep class uniffi.** { *; }
-dontwarn java.awt.**
-dontwarn com.sun.jna.**

# Tasker: a biblioteca lê os campos das entradas e saídas por reflexão.
-keep class app.audiophile.fora.** { *; }
-keep class com.joaomgcd.taskerpluginlibrary.** { *; }
-dontwarn com.joaomgcd.taskerpluginlibrary.**

# WorkManager: o Room acha o banco gerado (WorkDatabase_Impl) por reflexão.
-keep class * extends androidx.room.RoomDatabase { <init>(); }

# O rastro de uma falha nos relatos (aba Feedback) precisa dizer a classe e a linha. O código é aberto: não há
# o que esconder, só o encolhimento interessa.
-dontobfuscate
-keepattributes SourceFile,LineNumberTable
# Sem isto o R8 funde as exceções parecidas numa classe só, e o relato 21 trazia um erro do som com o nome de um da
# câmera. As que ninguém usa continuam saindo.
-keep,allowshrinking,allowobfuscation class * extends java.lang.Throwable
