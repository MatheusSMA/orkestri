#!/usr/bin/env bash
# Builds the Orkestri Wire Android app (android/build/orkestri-wire.apk) with the SDK's own tools: no Gradle.
# Needs the Android SDK (build-tools 36.1.0, platform android-35) and a JDK 17+ (Android Studio's by default).
# Signed with ~/.orkestri/wire.jks (made on the first build): keep it, a phone takes an update only with the same key.
set -euo pipefail
cd "$(dirname "$0")"
SDK="${ANDROID_HOME:-$LOCALAPPDATA/Android/Sdk}"
BT="$SDK/build-tools/36.1.0"
JAR="$SDK/platforms/android-35/android.jar"
JDK="${JAVA_HOME:-/c/Program Files/Android/Android Studio/jbr}"
KS="${ORK_WIRE_KEYSTORE:-$HOME/.orkestri/wire.jks}"
PASS="${ORK_WIRE_KS_PASS:-orkestri-wire}"
ZX=libs/zxing-core-3.5.3.jar

VERSION=$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' ../version.json)
IFS=. read -r MA MI PA <<<"$VERSION"
CODE=$((MA * 10000 + MI * 100 + PA))

if [ ! -f "$ZX" ]; then
  mkdir -p libs
  curl -sSfLo "$ZX" https://repo1.maven.org/maven2/com/google/zxing/core/3.5.3/core-3.5.3.jar
fi
[ "$(sha1sum "$ZX" | cut -d' ' -f1)" = ca1349214a356cd7958651b2d5a0e1f3811a9c4b ] || { echo "zxing jar checksum mismatch" >&2; exit 1; }

rm -rf build
mkdir -p build/gen build/classes build/assets
# Geist, the phone page's font, from the desktop app's own copy.
cp ../crates/app/assets/geist-400.ttf ../crates/app/assets/geist-600.ttf ../crates/app/assets/geist-700.ttf build/assets/
"$BT/aapt2" compile --dir res -o build/res.zip
"$BT/aapt2" link -I "$JAR" --manifest AndroidManifest.xml --java build/gen -A build/assets -o build/base.apk build/res.zip \
  --version-code "$CODE" --version-name "$VERSION"
"$JDK/bin/javac" -nowarn -Xlint:-options -source 8 -target 8 -encoding UTF-8 \
  -bootclasspath "$(cygpath -w "$JAR");$(cygpath -w "$BT/core-lambda-stubs.jar")" -cp "$ZX" -d build/classes $(find src build/gen -name '*.java')
"$JDK/bin/jar" cf build/classes.jar -C build/classes .
PATH="$JDK/bin:$PATH" "$BT/d8.bat" --release --min-api 29 --lib "$JAR" --output build build/classes.jar "$ZX"
(cd build && "$BT/aapt" add base.apk classes.dex >/dev/null)
"$BT/zipalign" -p -f 4 build/base.apk build/aligned.apk

if [ ! -f "$KS" ]; then
  mkdir -p "$(dirname "$KS")"
  "$JDK/bin/keytool" -genkeypair -keystore "$KS" -alias wire -keyalg RSA -keysize 2048 -validity 10000 \
    -storepass "$PASS" -keypass "$PASS" -dname "CN=Orkestri Wire"
fi
PATH="$JDK/bin:$PATH" "$BT/apksigner.bat" sign --ks "$KS" --ks-key-alias wire --ks-pass "pass:$PASS" --key-pass "pass:$PASS" \
  --out build/orkestri-wire.apk build/aligned.apk
echo "build/orkestri-wire.apk ($VERSION, $CODE)"
