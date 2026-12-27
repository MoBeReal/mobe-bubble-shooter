#!/usr/bin/env python3
"""Builds the Android app: android/build/MoBeBubbleShooter-v<version>-android.apk

Needs Python 3.8+, Rust, a JDK (11 or newer), and the Android SDK with
build-tools, a platform (API 35 or newer) and the NDK. Android Studio's SDK
Manager installs those three. Then:

    rustup target add aarch64-linux-android
    python android/build.py            build the .apk
    python android/build.py --install  ...and install it on a connected phone

The app is signed with release.keystore, from android-keys/mobe-bubble-shooter
next to the project folder, or else from android/signing. Android only accepts
an update signed with the same key, so the build stops if there is no key. To
only try the build, add --throwaway-key: that app can't update a released one.
Never publish the key.
"""

import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
OUT = HERE / "build"
KEYS = [
    ROOT.parent / "android-keys" / "mobe-bubble-shooter" / "release.keystore",
    HERE / "signing" / "release.keystore",
]
KEY_PASSWORD = "bubbleshooter"  # the key file itself is what must stay private
TARGET = "aarch64-linux-android"
MIN_SDK = 26
TARGET_SDK = 35  # Android warns about apps built for a version more than two behind the phone's own
WINDOWS = os.name == "nt"


def fail(message):
    sys.exit(f"error: {message}")


def run(*command, **options):
    command = [str(c) for c in command]
    print("  " + Path(command[0]).name, *command[1:3], "...")
    # .bat and .cmd tools need the Windows shell.
    if WINDOWS and command[0].lower().endswith((".bat", ".cmd")):
        command = ["cmd", "/c", *command]
    if subprocess.run(command, **options).returncode:
        fail(f"{Path(command[0]).name} failed")


def version_key(path):
    return [int(n) for n in re.findall(r"\d+", path.name)]


def newest(folder):
    found = sorted((p for p in folder.glob("*") if p.is_dir()), key=version_key)
    return found[-1] if found else None


def find_sdk():
    places = [os.environ.get("ANDROID_HOME"), os.environ.get("ANDROID_SDK_ROOT")]
    if WINDOWS:
        places.append(os.path.expandvars(r"%LOCALAPPDATA%\Android\Sdk"))
    places += [Path.home() / "Library/Android/sdk", Path.home() / "Android/Sdk"]
    for place in places:
        if place and (Path(place) / "build-tools").is_dir():
            return Path(place)
    fail("Android SDK not found: install it with Android Studio, or set ANDROID_HOME")


def tool(folder, *names):
    for name in names:
        for ending in ("", ".exe", ".bat"):
            if (folder / (name + ending)).is_file() and (WINDOWS or not ending):
                return folder / (name + ending)
        if shutil.which(name):
            return Path(shutil.which(name))
    fail(f"{names[0]} not found in {folder}")


def java_tool(name):
    home = os.environ.get("JAVA_HOME")
    if home and (Path(home) / "bin").is_dir():
        return tool(Path(home) / "bin", name)
    return shutil.which(name) or fail(f"{name} not found: install a JDK or set JAVA_HOME")


def find_key():
    for key in KEYS:
        if key.is_file():
            return key
    if "--throwaway-key" in sys.argv:
        return None
    fail("no signing key, looked for:\n  " + "\n  ".join(map(str, KEYS))
         + "\nPut the original key back. To only try the build, add --throwaway-key")


def make_throwaway_key():
    key = OUT / "throwaway.keystore"
    key.unlink(missing_ok=True)
    run(java_tool("keytool"), "-genkeypair", "-keystore", key, "-storetype", "PKCS12", "-storepass", KEY_PASSWORD,
        "-alias", "release", "-keyalg", "RSA", "-keysize", "3072", "-validity", "18250",
        "-dname", "CN=MoBe Bubble Shooter")
    return key


def build_library(sdk):
    env = dict(os.environ)
    setting = "CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
    if setting not in env:
        ndk = newest(sdk / "ndk") if (sdk / "ndk").is_dir() else None
        if ndk is None:
            fail("the NDK isn't installed: add it in Android Studio's SDK Manager")
        clang = f"{TARGET}{MIN_SDK}-clang" + (".cmd" if WINDOWS else "")
        linkers = list(ndk.glob(f"toolchains/llvm/prebuilt/*/bin/{clang}"))
        if not linkers:
            fail(f"{clang} not found in {ndk}")
        env[setting] = str(linkers[0])
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join([
        "-Clink-arg=-Wl,-z,max-page-size=16384",  # some newer phones use 16 KB memory pages
        # Compiled code records source paths. Leave this computer's folders
        # (and so its user name) out of the app.
        f"--remap-path-prefix={Path.home()}=home",
        f"--remap-path-prefix={ROOT}=game",
    ])
    extra = env.get("CARGO_EXTRA_ARGS", "").split()
    target_dir = OUT / "cargo"
    run("cargo", "build", "--release", "--locked", "--target", TARGET, "--target-dir", target_dir,
        "--manifest-path", HERE / "native" / "Cargo.toml", *extra, env=env)
    return target_dir / TARGET / "release" / "libbubbleshooter.so"


def main():
    version = re.search(r'^version = "(\d+)\.(\d+)\.(\d+)"', (ROOT / "Cargo.toml").read_text(), re.M)
    if not version:
        fail("no version in Cargo.toml")
    name = ".".join(version.groups())
    major, minor, patch = map(int, version.groups())
    code = major * 10000 + minor * 100 + patch

    key = find_key()
    sdk = find_sdk()
    tools = newest(sdk / "build-tools")
    platform = sdk / "platforms" / f"android-{TARGET_SDK}" / "android.jar"
    if not platform.exists():
        platform = newest(sdk / "platforms") / "android.jar"
    print(f"MoBe Bubble Shooter {name} for Android ({tools.name}, {platform.parent.name})")
    OUT.mkdir(exist_ok=True)

    print("1. the game")
    library = build_library(sdk)

    print("2. resources")
    resources, unsigned = OUT / "resources.zip", OUT / "unsigned.apk"
    aapt2 = tool(tools, "aapt2")
    run(aapt2, "compile", "--dir", HERE / "res", "-o", resources)
    run(aapt2, "link", "-o", unsigned, "-I", platform, "--manifest", HERE / "AndroidManifest.xml",
        "--min-sdk-version", MIN_SDK, "--target-sdk-version", TARGET_SDK,
        "--version-code", code, "--version-name", name, resources)

    print("3. the Android shell")
    classes = OUT / "classes"
    shutil.rmtree(classes, ignore_errors=True)
    classes.mkdir()
    run(java_tool("javac"), "-nowarn", "-Xlint:-options", "-source", "8", "-target", "8", "-encoding", "UTF-8",
        "-bootclasspath", platform, "-d", classes, *sorted((HERE / "java").rglob("*.java")))
    dexer = tool(tools, "d8", "dx", "dalvik-exchange")
    if dexer.stem == "d8":
        run(dexer, "--release", "--min-api", MIN_SDK, "--lib", platform, "--output", OUT, *classes.rglob("*.class"))
    else:
        run(dexer, "--dex", f"--min-sdk-version={MIN_SDK}", f"--output={OUT / 'classes.dex'}", classes)

    print("4. packaging and signing")
    with zipfile.ZipFile(unsigned, "a", zipfile.ZIP_DEFLATED) as apk:
        apk.write(OUT / "classes.dex", "classes.dex")
        apk.write(library, "lib/arm64-v8a/libbubbleshooter.so")
    aligned = OUT / "aligned.apk"
    run(tool(tools, "zipalign"), "-f", "4", unsigned, aligned)
    if key is None:
        key = make_throwaway_key()
    apk = OUT / f"MoBeBubbleShooter-v{name}-android.apk"
    run(tool(tools, "apksigner"), "sign", "--ks", key, "--ks-pass", f"pass:{KEY_PASSWORD}", "--out", apk, aligned)
    print(f"\nBuilt {apk.relative_to(ROOT)} ({apk.stat().st_size / 1e6:.1f} MB)")

    if "--install" in sys.argv:
        run(tool(sdk / "platform-tools", "adb"), "install", "-r", apk)


if __name__ == "__main__":
    main()
