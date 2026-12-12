import argparse
import os
import re
import secrets
import shutil
import string
import subprocess
import sys
import tempfile
import time
import urllib.request
import zipfile

try:
    import winreg
except ImportError:  # pragma: no cover - this script is Windows-only
    winreg = None

# Configure stdout for UTF-8 encoding to prevent UnicodeEncodeError
sys.stdout.reconfigure(encoding="utf-8")
sys.stderr.reconfigure(encoding="utf-8")

# --- Configuration ---
REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
VS_CONFIG_PATH = os.path.join(REPO_ROOT, ".vsconfig")
RUST_TOOLCHAIN_PATH = os.path.join(REPO_ROOT, "rust-toolchain.toml")

MAVEN_DOWNLOAD_PAGE = "https://dlcdn.apache.org/maven/maven-3/"
MAVEN_VERSION_FALLBACK = "3.9.16"
MAVEN_INSTALL_DIR = os.path.join(
    os.environ.get("LOCALAPPDATA", tempfile.gettempdir()), "Programs", "Maven"
)
LEGACY_MAVEN_INSTALL_DIR = r"C:\Program Files\Maven"

DOCKER_IMAGE = "mcr.microsoft.com/mssql/server:2022-latest"

# Matches the preference order in tools/sqlserver-baseline/Drivers.cs; the
# baseline loader connects through the first installed driver.
SQL_SERVER_ODBC_DRIVERS = (
    "ODBC Driver 18 for SQL Server",
    "ODBC Driver 17 for SQL Server",
    "SQL Server",
)

BASELINE_TOOL_PROJECT = os.path.join(REPO_ROOT, "tools", "sqlserver-baseline")


def run_command(cmd, info_msg=None, cwd=None):
    if info_msg:
        print(f"🚀 {info_msg}...")
    try:
        # shell=True is required for winget execution and path expansion.
        return subprocess.run(
            cmd, shell=True, capture_output=True, text=True, cwd=cwd, check=False
        )
    except Exception as error:
        print(f"❌ Execution Error: {error}")
        return subprocess.CompletedProcess(cmd, -1, "", str(error))


def is_winget_success(result):
    """
    Returns True if winget succeeded or reported the package as already
    present/up to date. Those outcomes use non-zero exit codes:
    0x8a15003f (no upgrade found), 0x8a15002b (update not applicable), and
    0x8a150061 (package already installed).
    """
    if not result:
        return False

    SUCCESS_CODES = (-1978335169, -1978335189, -1978335135)
    if result.returncode == 0 or result.returncode in SUCCESS_CODES:
        return True

    output = (result.stdout + result.stderr).lower()
    success_keywords = [
        "no available upgrade found",
        "no newer package versions",
        "already installed",
    ]
    return any(key in output for key in success_keywords)


def install_or_update_app(name, tool_id):
    """Install or update one winget package; return False only if it is absent."""
    # 1. Check if tool is installed
    check_cmd = run_command(f"winget list --id {tool_id} --exact", f"Checking {name}")

    if check_cmd.returncode != 0:
        # 2. Not found -> Install
        install_res = run_command(
            f"winget install --id {tool_id} --source winget --exact --silent --accept-package-agreements --accept-source-agreements",
            f"Installing {name}",
        )
        # Winget reports "already installed" and "no available upgrade" with
        # non-zero codes, and some installers surface 3010/1641 when a reboot
        # is required after a successful install.
        if is_winget_success(install_res) or install_res.returncode in (3010, 1641):
            print(f"✅ {name} installed successfully.")
            return True
        details = (install_res.stderr or install_res.stdout or "").strip()
        print(
            f"❌ Failed to install {name} (exit {install_res.returncode}): {details}"
        )
        return False

    # 3. Found -> Try Upgrade; presence is what the setup needs.
    upgrade_res = run_command(
        f"winget upgrade --id {tool_id} --source winget --exact --silent --accept-package-agreements",
        f"Checking for updates to {name}",
    )

    if is_winget_success(upgrade_res):
        print(f"✅ {name} is up to date.")
    else:
        print(f"⚠️  {name} upgrade check encountered a notice.")
    return True


def latest_maven_version():
    """Return the newest Maven 3.9.x advertised by the download page."""
    try:
        with urllib.request.urlopen(MAVEN_DOWNLOAD_PAGE, timeout=15) as response:
            page = response.read().decode("utf-8", "replace")
        versions = re.findall(r'href="(3\.9\.\d+)/"', page)
        if versions:
            return max(versions, key=lambda value: int(value.rsplit(".", 1)[1]))
    except Exception as error:
        print(
            f"⚠️  Could not query {MAVEN_DOWNLOAD_PAGE} ({error}); "
            f"using {MAVEN_VERSION_FALLBACK}."
        )
    return MAVEN_VERSION_FALLBACK


def find_maven():
    """Return the mvn.cmd path when Maven is already available, else None."""
    found = shutil.which("mvn")
    if found:
        return found
    for directory in (MAVEN_INSTALL_DIR, LEGACY_MAVEN_INSTALL_DIR):
        candidate = os.path.join(directory, "bin", "mvn.cmd")
        if os.path.exists(candidate):
            return candidate
    return None


def set_user_environment(name, value, kind=None):
    """Set a persistent user environment variable without the setx 1024-char limit."""
    if winreg is None:
        raise RuntimeError("winreg is only available on Windows")
    if kind is None:
        kind = winreg.REG_EXPAND_SZ
    with winreg.OpenKey(
        winreg.HKEY_CURRENT_USER, "Environment", 0, winreg.KEY_SET_VALUE
    ) as key:
        winreg.SetValueEx(key, name, 0, kind, value)
    os.environ[name] = value


def add_to_user_path(directory):
    """Append to the user PATH once, preserving its registry value type."""
    if winreg is None:
        raise RuntimeError("winreg is only available on Windows")
    target = os.path.normcase(os.path.normpath(directory))
    with winreg.OpenKey(
        winreg.HKEY_CURRENT_USER, "Environment", 0, winreg.KEY_READ
    ) as key:
        try:
            current, kind = winreg.QueryValueEx(key, "Path")
        except FileNotFoundError:
            current, kind = "", winreg.REG_EXPAND_SZ

    entries = [entry for entry in current.split(os.pathsep) if entry]
    if any(os.path.normcase(os.path.normpath(entry)) == target for entry in entries):
        return

    entries.append(directory)
    if kind not in (winreg.REG_SZ, winreg.REG_EXPAND_SZ):
        kind = winreg.REG_EXPAND_SZ
    set_user_environment("Path", os.pathsep.join(entries), kind)


def install_maven_manual():
    """Download Maven, extract it under LOCALAPPDATA, and add it to the user PATH."""
    existing = find_maven()
    if existing:
        add_to_user_path(os.path.dirname(existing))
        print(f"✅ Maven is already available at {existing}.")
        return True

    version = latest_maven_version()
    url = f"{MAVEN_DOWNLOAD_PAGE}{version}/binaries/apache-maven-{version}-bin.zip"
    print(f"📦 Downloading Maven {version}...")

    temp_dir = tempfile.mkdtemp(prefix="flex-odbc-maven-")
    zip_path = os.path.join(temp_dir, "maven.zip")
    try:
        result = run_command(
            f'curl -L --fail --silent --show-error "{url}" -o "{zip_path}"',
            "Downloading Maven binary",
        )
        if result.returncode != 0:
            raise RuntimeError(
                f"curl exited with {result.returncode}: {result.stderr.strip()}"
            )

        with zipfile.ZipFile(zip_path) as archive:
            archive.extractall(temp_dir)

        inner_folder = os.path.join(temp_dir, f"apache-maven-{version}")
        if not os.path.isdir(inner_folder):
            raise RuntimeError(f"the archive did not contain {inner_folder}")

        os.makedirs(MAVEN_INSTALL_DIR, exist_ok=True)
        for item in os.listdir(inner_folder):
            shutil.move(
                os.path.join(inner_folder, item),
                os.path.join(MAVEN_INSTALL_DIR, item),
            )
    except (OSError, RuntimeError, zipfile.BadZipFile) as error:
        print(f"❌ Maven installation failed: {error}")
        print(f"   Download URL: {url}")
        return False
    finally:
        shutil.rmtree(temp_dir, ignore_errors=True)

    maven_bin = os.path.join(MAVEN_INSTALL_DIR, "bin")
    set_user_environment("MAVEN_HOME", MAVEN_INSTALL_DIR)
    add_to_user_path(maven_bin)
    os.environ["PATH"] = os.pathsep.join(
        filter(None, [os.environ.get("PATH", ""), maven_bin])
    )
    print(f"✅ Maven {version} installed at {MAVEN_INSTALL_DIR}.")
    return True


def rustup_executable():
    found = shutil.which("rustup")
    if found:
        return found
    candidate = os.path.join(
        os.environ.get("USERPROFILE", ""), ".cargo", "bin", "rustup.exe"
    )
    return candidate if os.path.exists(candidate) else "rustup"


def install_rust_toolchain():
    """Install the toolchain and components pinned in rust-toolchain.toml."""
    channel = "stable"
    components = ["rustfmt", "clippy"]
    if os.path.exists(RUST_TOOLCHAIN_PATH):
        with open(RUST_TOOLCHAIN_PATH, encoding="utf-8") as file:
            text = file.read()
        channel_match = re.search(r'^\s*channel\s*=\s*"([^"]+)"', text, re.MULTILINE)
        if channel_match:
            channel = channel_match.group(1)
        components_match = re.search(
            r"^\s*components\s*=\s*\[([^\]]*)\]", text, re.MULTILINE
        )
        if components_match:
            components = re.findall(r'"([^"]+)"', components_match.group(1))

    command = f'"{rustup_executable()}" toolchain install {channel}'
    for component in components:
        command += f" --component {component}"

    result = run_command(command, f"Installing Rust {channel}")
    if result.returncode == 0:
        print(f"✅ Rust {channel} is installed.")
    else:
        print(
            f"⚠️  Could not install Rust {channel} now; "
            "cargo will install it on first use."
        )


def find_visual_studio():
    """Locate any Visual Studio installation (Community/Professional/Enterprise/Build Tools)."""
    program_files_x86 = os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")
    vswhere = os.path.join(
        program_files_x86, "Microsoft Visual Studio", "Installer", "vswhere.exe"
    )
    if not os.path.exists(vswhere):
        return None

    result = run_command(
        f'"{vswhere}" -latest -products * -property installationPath'
    )
    installation = (result.stdout or "").strip()
    return installation.splitlines()[0] if installation else None


def sync_visual_studio_workloads():
    if not os.path.exists(VS_CONFIG_PATH):
        print("⚠️  .vsconfig not found; skipping Visual Studio workload sync.")
        return

    program_files_x86 = os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")
    installer = os.path.join(
        program_files_x86, "Microsoft Visual Studio", "Installer", "setup.exe"
    )
    installation = find_visual_studio()
    if not installation or not os.path.exists(installer):
        print("⚠️  Visual Studio installation not found; skipping workload sync.")
        return

    result = run_command(
        f'"{installer}" modify --installPath "{installation}" '
        f'--config "{VS_CONFIG_PATH}" --passive --norestart',
        "Applying .vsconfig to Visual Studio",
    )
    # 3010/1641 mean success but a reboot/restart is required.
    if result.returncode in (0, 1641, 3010):
        print("✅ Visual Studio workloads synced.")
    else:
        print(f"⚠️  Visual Studio workload sync returned {result.returncode}.")


def generate_strong_password(length=16):
    """Generates a password that satisfies SQL Server's complexity requirements."""
    alphabet = string.ascii_letters + string.digits + "!#%^*()-_=+"
    while True:
        password = "".join(secrets.choice(alphabet) for _ in range(length))
        # Ensure it has at least one of each required type
        if (
            any(c.islower() for c in password)
            and any(c.isupper() for c in password)
            and any(c.isdigit() for c in password)
            and any(c in "!#%^*()-_=+" for c in password)
        ):
            return password


def sql_server_password():
    """Use MSSQL_SA_PASSWORD when supplied; never print or setx a generated secret."""
    password = os.environ.get("MSSQL_SA_PASSWORD")
    if password:
        return password

    password = generate_strong_password()
    secret_dir = os.path.join(
        os.environ.get("LOCALAPPDATA", tempfile.gettempdir()), "flex-odbc"
    )
    secret_path = os.path.join(secret_dir, "sqlserver-password.txt")
    os.makedirs(secret_dir, exist_ok=True)
    with open(secret_path, "w", encoding="utf-8") as file:
        file.write(password)
    print(f"🔐 Generated SA password written to {secret_path} (not printed).")
    return password


def find_docker():
    found = shutil.which("docker")
    if found:
        return found
    candidate = os.path.join(
        os.environ.get("ProgramFiles", r"C:\Program Files"),
        "Docker",
        "Docker",
        "resources",
        "bin",
        "docker.exe",
    )
    return candidate if os.path.exists(candidate) else None


def docker_daemon_ready(docker):
    """Return True only when the Docker engine answers, not just the CLI."""
    try:
        probe = subprocess.run(
            [docker, "info"], capture_output=True, text=True, timeout=30
        )
    except (OSError, subprocess.TimeoutExpired):
        return False
    return probe.returncode == 0


def ensure_docker():
    docker = find_docker()
    if not docker:
        install_or_update_app("Docker Desktop", "Docker.DockerDesktop")
        docker = find_docker()

    if not docker:
        print(
            "❌ Docker was not found after installation. Start Docker Desktop "
            "(and sign out/reboot if prompted), then re-run setup-env.py "
            "--with-sqlserver."
        )
        return None

    if not docker_daemon_ready(docker):
        print(
            "❌ The Docker engine is not reachable. If Docker Desktop is "
            "installed, start it and wait for it to finish starting; if it is "
            "not installed, install Docker Desktop. Then re-run "
            "setup-env.py --with-sqlserver."
        )
        return None

    return docker


def deploy_sql_server(docker, container_name="sql_server_dev"):
    password = sql_server_password()

    subprocess.run([docker, "rm", "-f", container_name], capture_output=True)

    # Pass the password through the environment so it is not visible in argv.
    env = os.environ.copy()
    env["MSSQL_SA_PASSWORD"] = password
    cmd = [
        docker,
        "run",
        "-e",
        "ACCEPT_EULA=Y",
        "-e",
        "MSSQL_SA_PASSWORD",
        "-p",
        "1433:1433",
        "--name",
        container_name,
        "--restart",
        "unless-stopped",
        "-d",
        DOCKER_IMAGE,
    ]

    print("🚀 Starting SQL Server container...")
    result = subprocess.run(cmd, capture_output=True, text=True, env=env)

    if result.returncode != 0:
        print(f"❌ Docker run failed: {result.stderr.strip()}")
        return False

    print("⏳ Waiting 15 seconds for SQL Engine to initialize...")
    time.sleep(15)

    check = subprocess.run(
        [docker, "inspect", "-f", "{{.State.Status}}", container_name],
        capture_output=True,
        text=True,
    )
    status = check.stdout.strip()

    if status == "running":
        print("✅ SQL Server is running on localhost:1433.")
        return True

    print(f"❌ Container is not running (status: {status!r}). Checking logs...")
    logs = subprocess.run(
        [docker, "logs", container_name], capture_output=True, text=True
    )
    print(f"--- LOG TAIL ---\n{logs.stdout[-500:]}")
    return False


def find_dotnet():
    """Return the dotnet executable path, checking PATH before Program Files."""
    found = shutil.which("dotnet")
    if found:
        return found
    candidate = os.path.join(
        os.environ.get("ProgramFiles", r"C:\Program Files"), "dotnet", "dotnet.exe"
    )
    return candidate if os.path.exists(candidate) else None


def sql_server_odbc_driver():
    """Return an installed SQL Server ODBC driver name, or None."""
    if winreg is None:
        return None
    try:
        with winreg.OpenKey(
            winreg.HKEY_LOCAL_MACHINE,
            r"SOFTWARE\ODBC\ODBCINST.INI\ODBC Drivers",
        ) as key:
            installed = set()
            index = 0
            while True:
                try:
                    installed.add(winreg.EnumValue(key, index)[0].lower())
                except OSError:
                    break
                index += 1
    except OSError:
        return None

    for name in SQL_SERVER_ODBC_DRIVERS:
        if name.lower() in installed:
            return name
    return None


def load_baseline_fixture(dotnet):
    """Create flex_odbc_test and load its fixture through the baseline tool."""
    print("🚀 Loading the SQL Server baseline fixture...")
    try:
        result = subprocess.run(
            [
                dotnet,
                "run",
                "--project",
                BASELINE_TOOL_PROJECT,
                "-c",
                "Release",
                "--",
                "load",
            ],
            capture_output=True,
            text=True,
            errors="replace",
            cwd=REPO_ROOT,
        )
    except OSError as error:
        print(f"❌ Could not start the baseline loader: {error}")
        print("   Fix the error above, then re-run setup-env.py --with-sqlserver.")
        return False

    if result.returncode != 0:
        details = "\n".join(
            part.strip()
            for part in (result.stderr, result.stdout)
            if part and part.strip()
        )
        print(f"❌ Baseline fixture load failed (exit {result.returncode}): {details}")
        print("   Fix the error above, then re-run setup-env.py --with-sqlserver.")
        return False

    summary = [line for line in (result.stdout or "").splitlines() if line.strip()]
    if summary:
        print(f"✅ Baseline fixture loaded: {summary[-1]}")
    else:
        print("✅ Baseline fixture loaded.")
    return True


def install_dev_stack(with_sqlserver=False):
    failures = []

    # 1. Standard Winget tools
    tools = {
        "Visual Studio 2022": "Microsoft.VisualStudio.2022.Community",
        "Visual Studio Code": "Microsoft.VisualStudioCode",
        "Git": "Git.Git",
        "Rust (rustup)": "Rustlang.Rustup",
        "Microsoft OpenJDK 21": "Microsoft.OpenJDK.21",
        "C# .NET 10 SDK": "Microsoft.DotNet.SDK.10",
    }

    for name, tool_id in tools.items():
        if not install_or_update_app(name, tool_id):
            failures.append(name)

    # 2. Toolchain pieces managed outside winget
    install_rust_toolchain()
    if not install_maven_manual():
        failures.append("Maven")
    sync_visual_studio_workloads()

    # 3. Optional SQL Server capture environment: the container plus the fixture
    #    that tools/sqlserver-baseline captures against. The tool owns the schema
    #    and data, so this only drives its `load` command.
    if with_sqlserver:
        docker = ensure_docker()
        if not docker or not deploy_sql_server(docker):
            failures.append("Docker Desktop / SQL Server")
        else:
            driver = sql_server_odbc_driver()
            dotnet = find_dotnet()
            if not driver:
                print(
                    "❌ No SQL Server ODBC driver was found (ODBC Driver 18/17 or "
                    "the legacy 'SQL Server' driver). Install one, then re-run "
                    "setup-env.py --with-sqlserver to load the fixture."
                )
                failures.append("SQL Server ODBC driver / baseline fixture")
            elif not dotnet:
                print(
                    "❌ dotnet was not found. Install the .NET 10 SDK, then "
                    "re-run setup-env.py --with-sqlserver to load the fixture."
                )
                failures.append("SQL Server baseline fixture")
            elif not load_baseline_fixture(dotnet):
                failures.append("SQL Server baseline fixture")

    print("\n" + "=" * 40)
    if failures:
        print("❌ SETUP INCOMPLETE")
        print("=" * 40)
        print("Not ready: " + ", ".join(failures))
        print("Fix the errors above, then re-run setup-env.py.")
        print("=" * 40)
        return False

    print("✅ FULL STACK SETUP COMPLETE!")
    print("=" * 40)
    print("1. RESTART your terminal (to refresh PATH/JAVA_HOME/CARGO).")
    print(r"2. Build and test: .\scripts\test.ps1")
    print(r"3. Optional SQL Server: py .\scripts\setup-env.py --with-sqlserver")
    print("   (starts sql_server_dev and loads the flex_odbc_test fixture)")
    print("=" * 40)
    return True


def main():
    parser = argparse.ArgumentParser(
        description="Set up the flex-odbc Windows development environment."
    )
    parser.add_argument(
        "--with-sqlserver",
        action="store_true",
        help="Also install Docker Desktop and start the SQL Server 2022 container.",
    )
    args = parser.parse_args()

    if os.name != "nt":
        print("❌ This script is designed for Windows.")
        return 1
    if winreg is None:
        print("❌ Could not import winreg; this script requires Windows.")
        return 1

    import ctypes

    if not ctypes.windll.shell32.IsUserAnAdmin():
        print(
            "⚠️  Warning: run as ADMINISTRATOR if winget needs to install "
            "machine-wide packages."
        )

    return 0 if install_dev_stack(args.with_sqlserver) else 1


if __name__ == "__main__":
    sys.exit(main())
