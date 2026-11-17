# Prepara o ambiente Android SOMENTE nesta sessão do PowerShell (nada é gravado no Windows).
# Uso: . .\scripts\android-env.ps1   (com o ponto, para valer na sessão atual)
# Os SDKs ficam em F:\SDK; ajuste $Root se mudarem de lugar.

$Root = 'F:\SDK'
$env:JAVA_HOME = Join-Path $Root 'jdk-17'
$env:ANDROID_HOME = Join-Path $Root 'android'
$env:ANDROID_SDK_ROOT = $env:ANDROID_HOME
$ndk = Get-ChildItem (Join-Path $env:ANDROID_HOME 'ndk') -Directory -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1
if ($ndk) { $env:NDK_HOME = $ndk.FullName; $env:ANDROID_NDK_HOME = $ndk.FullName }
$env:Path = @(
  (Join-Path $env:JAVA_HOME 'bin'),
  (Join-Path $env:ANDROID_HOME 'platform-tools'),
  (Join-Path $env:ANDROID_HOME 'cmdline-tools\latest\bin'),
  # `emulator -avd <nome>` (the emulator binary lives outside platform-tools)
  (Join-Path $env:ANDROID_HOME 'emulator'),
  $env:Path
) -join ';'

# Wireless debugging: with the default discovery backend adb does not find the phone on this machine
# (`adb mdns services` stays empty); this one does. Restart the server once after loading the script
# if adb was already running (`adb kill-server`).
$env:ADB_MDNS_OPENSCREEN = '1'

# Where the virtual devices live: next to the SDK, since the system drive is small. Without this the
# emulator looks in the user's profile and finds none.
$avdHome = Join-Path $Root 'avd'
if (Test-Path $avdHome) { $env:ANDROID_AVD_HOME = $avdHome }


# rquickjs (the solver's JS engine) has no prebuilt bindings for Android, so bindgen needs libclang
# (installed from the `libclang` PyPI wheel into F:\SDK\libclang) and the NDK sysroot.
$libclang = Join-Path $Root 'libclang\clang\native'
if (Test-Path $libclang) { $env:LIBCLANG_PATH = $libclang }
if ($ndk) {
  $llvm = Join-Path $ndk.FullName 'toolchains\llvm\prebuilt\windows-x86_64'
  $sysroot = Join-Path $llvm 'sysroot'
  # clang's own headers (stdbool.h and friends) live in its resource directory, not in the sysroot
  $resource = Get-ChildItem (Join-Path $llvm 'lib\clang') -Directory -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1
  # bindgen splits these arguments like a shell, which eats backslashes: paths go with forward slashes
  $builtin = if ($resource) { " -isystem $((Join-Path $resource.FullName 'include').Replace('\', '/'))" } else { '' }
  $sysroot = $sysroot.Replace('\', '/')
  $targets = @{ 'aarch64_linux_android' = 'aarch64-linux-android'; 'armv7_linux_androideabi' = 'armv7a-linux-androideabi'; 'i686_linux_android' = 'i686-linux-android'; 'x86_64_linux_android' = 'x86_64-linux-android' }
  foreach ($key in $targets.Keys) {
    $triple = $targets[$key]
    Set-Item "env:CC_$key" (Join-Path $llvm "bin\${triple}24-clang.cmd")
    Set-Item "env:CXX_$key" (Join-Path $llvm "bin\${triple}24-clang++.cmd")
    Set-Item "env:AR_$key" (Join-Path $llvm 'bin\llvm-ar.exe')
    Set-Item "env:BINDGEN_EXTRA_CLANG_ARGS_$key" "--sysroot=$sysroot --target=${triple}24$builtin"
  }
}

Write-Host "JAVA_HOME=$env:JAVA_HOME"
Write-Host "ANDROID_HOME=$env:ANDROID_HOME"
Write-Host "NDK_HOME=$env:NDK_HOME"
