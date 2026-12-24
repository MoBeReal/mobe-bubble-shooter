#!/usr/bin/env python3
"""Builds the Android app: android/build/MoBeBubbleShooter-v<version>-android.apk

Needs Python 3.8+, Rust, a JDK (11 or newer), and the Android SDK with
build-tools, a platform (API 34 or newer) and the NDK. Android Studio's SDK
Manager installs those three. Then:

    rustup target add aarch64-linux-android
    python android/build.py            build the .apk
    python android/build.py --install  ...and install it on a connected phone

Android only accepts an update signed with the same key as the installed app.
To sign with your key, set these environment variables:

    KEYSTORE            the key file
    KEYSTORE_PASSWORD   its password
    KEYSTORE_CERT       optional: stop if the key isn't the one with this
                        SHA-256 fingerprint

Without them, a temporary key is made in android/build: fine for trying the
app, but it can't update an app signed with another key. Never publish your
key file or its password.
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
TARGET = "aarch64-linux-android"
MIN_SDK = 26
TARGET_SDK = 34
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


def signing_key():
    """The key file and its password: yours if KEYSTORE is set, or else a temporary one."""
    if os.environ.get("KEYSTORE"):
        key, password = Path(os.environ["KEYSTORE"]), os.environ.get("KEYSTORE_PASSWORD")
        if not key.is_file():
            fail(f"KEYSTORE is set, but there is no file at {key}")
        if not password:
            fail("KEYSTORE is set, but KEYSTORE_PASSWORD isn't")
        return key, password
    print("  KEYSTORE isn't set: using a temporary key, which can't update an app signed with another one")
    key, password = OUT / "temporary.keystore", "temporary"
    if not key.exists():
        run(java_tool("keytool"), "-genkeypair", "-keystore", key, "-storetype", "PKCS12", "-storepass", password,
            "-alias", "temporary", "-keyalg", "RSA", "-keysize", "2048", "-validity", "10000",
            "-dname", "CN=MoBe Bubble Shooter test")
    return key, password


def check_signature(apksigner, apk):
    """Stops if KEYSTORE_CERT is set and the app is signed with another key."""
    expected = os.environ.get("KEYSTORE_CERT", "").lower()
    if not expected:
        return
    command = [str(apksigner), "verify", "--print-certs", str(apk)]
    if WINDOWS:
        command = ["cmd", "/c", *command]
    result = subprocess.run(command, stdout=subprocess.PIPE, universal_newlines=True)
    if result.returncode or f"certificate sha-256 digest: {expected}" not in result.stdout.lower():
        apk.unlink()
        fail("the app isn't signed with the key that KEYSTORE_CERT names")


def main():
    version = re.search(r'^version = "(\d+)\.(\d+)\.(\d+)"', (ROOT / "Cargo.toml").read_text(), re.M)
    if not version:
        fail("no version in Cargo.toml")
    name = ".".join(version.groups())
    major, minor, patch = map(int, version.groups())
    code = major * 10000 + minor * 100 + patch

    sdk = find_sdk()
    tools = newest(sdk / "build-tools")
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
    key, password = signing_key()
    apk = OUT / f"MoBeBubbleShooter-v{name}-android.apk"
    apksigner = tool(tools, "apksigner")
    run(apksigner, "sign", "--ks", key, "--ks-pass", "env:KEYSTORE_PASSWORD", "--out", apk, aligned,
        env={**os.environ, "KEYSTORE_PASSWORD": password})
    check_signature(apksigner, apk)
    print(f"\nBuilt {apk.relative_to(ROOT)} ({apk.stat().st_size / 1e6:.1f} MB)")

    if "--install" in sys.argv:
        run(tool(sdk / "platform-tools", "adb"), "install", "-r", apk)


if __name__ == "__main__":
    main()
