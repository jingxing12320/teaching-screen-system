import os
import tarfile
from pathlib import Path

import paramiko

HOST = "47.94.81.218"
PORT = 22
USER = "root"
PASSWORD = "Langweixian0428"
LOCAL_ROOT = Path(r"C:\Users\CH\Desktop\实验室信息化系统源代码\实验室信息化系统源代码\teaching-screen-main")
LOCAL_TAR = LOCAL_ROOT.parent / "teaching-screen-main-deploy.tar.gz"
REMOTE_BASE = "/root/apps"
REMOTE_DIR = f"{REMOTE_BASE}/teaching-screen-main"
REMOTE_TAR = f"{REMOTE_BASE}/teaching-screen-main-deploy.tar.gz"
LOG_PATH = f"{REMOTE_DIR}/backend/app.log"
PID_PATH = f"{REMOTE_DIR}/backend/app.pid"

EXCLUDES = {"node_modules", "dist", "build", ".git", ".cursor"}


def make_tarball():
    if LOCAL_TAR.exists():
        LOCAL_TAR.unlink()
    with tarfile.open(LOCAL_TAR, "w:gz") as tar:
        for root, dirs, files in os.walk(LOCAL_ROOT):
            dirs[:] = [d for d in dirs if d not in EXCLUDES]
            rel_root = os.path.relpath(root, LOCAL_ROOT)
            for name in files:
                if name == ".DS_Store":
                    continue
                full = Path(root) / name
                rel = Path(rel_root) / name if rel_root != "." else Path(name)
                tar.add(full, arcname=str(rel))
    print(f"Created tarball: {LOCAL_TAR}")


def ssh_connect():
    client = paramiko.SSHClient()
    client.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    client.connect(
        hostname=HOST,
        port=PORT,
        username=USER,
        password=PASSWORD,
        timeout=30,
        banner_timeout=30,
        auth_timeout=30,
    )
    return client


def run(client, command, timeout=1200, check=True):
    print(f"\n>>> {command}")
    stdin, stdout, stderr = client.exec_command(command, timeout=timeout)
    exit_code = stdout.channel.recv_exit_status()
    out = stdout.read().decode("utf-8", "ignore")
    err = stderr.read().decode("utf-8", "ignore")
    if out:
        print(out)
    if err:
        print(err)
    if check and exit_code != 0:
        raise RuntimeError(f"Command failed ({exit_code}): {command}")
    return exit_code, out, err


def upload_tarball(client):
    sftp = client.open_sftp()
    try:
        sftp.mkdir(REMOTE_BASE)
    except IOError:
        pass
    sftp.put(str(LOCAL_TAR), REMOTE_TAR)
    sftp.close()
    print(f"Uploaded to {REMOTE_TAR}")


def main():
    make_tarball()
    client = ssh_connect()
    try:
        run(client, "bash -lc 'mkdir -p /root/apps && uname -a && python3 --version'")
        run(client, "bash -lc 'if ! command -v node >/dev/null 2>&1; then apt-get update -y && apt-get install -y curl ca-certificates && curl -fsSL https://deb.nodesource.com/setup_20.x | bash - && apt-get install -y nodejs; fi; node -v; npm -v'", timeout=1800)
        upload_tarball(client)
        run(client, f"bash -lc 'rm -rf {REMOTE_DIR} && mkdir -p {REMOTE_DIR} && tar -xzf {REMOTE_TAR} -C {REMOTE_DIR}'", timeout=600)
        run(client, f"bash -lc 'cd {REMOTE_DIR}/admin-frontend && npm ci && npm run build'", timeout=1800)
        run(client, f"bash -lc 'cd {REMOTE_DIR}/big-screen-frontend && npm ci && npm run build'", timeout=1800)
        run(client, f"bash -lc 'cd {REMOTE_DIR}/backend && npm ci && npm run build'", timeout=1800)
        run(client, f"bash -lc 'if [ -f {PID_PATH} ] && kill -0 $(cat {PID_PATH}) 2>/dev/null; then kill $(cat {PID_PATH}) || true; sleep 2; fi; cd {REMOTE_DIR}/backend && nohup env PORT=3000 NODE_ENV=production npm run start:prod > {LOG_PATH} 2>&1 & echo $! > {PID_PATH}; sleep 8; cat {PID_PATH}; echo ====LOG====; tail -n 80 {LOG_PATH}'", timeout=300)
        run(client, "bash -lc 'ss -lntp | grep :3000 || true; curl -I http://127.0.0.1:3000/health || true; curl -I http://127.0.0.1:3000/admin || true; curl -I http://127.0.0.1:3000/screen || true'", timeout=120)
    finally:
        client.close()


if __name__ == "__main__":
    main()
