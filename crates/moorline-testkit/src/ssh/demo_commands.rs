//! Canned output of everyday commands, plus what the conformance suite runs.

use super::CannedOutput;
use crate::conformance::session_manager::{BIG_OUTPUT_BYTES, BIG_OUTPUT_COMMAND, STDERR_COMMAND};

const UPTIME: &str = " 10:00:00 up 12 days,  5:00,  1 user,  load average: 0.42, 0.37, 0.30\n";

const DF: &str = "\
Filesystem      Size  Used Avail Use% Mounted on
/dev/sda1        40G   17G   21G  45% /
/dev/sdb1       100G   60G   35G  64% /var/lib/docker
tmpfs           3.9G     0  3.9G   0% /dev/shm
";

const FREE: &str = "\
               total        used        free      shared  buff/cache   available
Mem:            7936        2311        3120          41        2505        5625
Swap:           2047           0        2047
";

const UNAME: &str =
    "Linux fake 6.12.48-1-amd64 #1 SMP PREEMPT_DYNAMIC Debian 6.12.48-1 x86_64 GNU/Linux\n";

const LS_LA: &str = "\
total 20
drwxr-x--- 4 deploy deploy 4096 Dec 20 09:58 .
drwxr-xr-x 3 root   root   4096 Dec  1 12:00 ..
drwx------ 2 deploy deploy 4096 Dec  1 12:00 .ssh
drwxr-xr-x 2 deploy deploy 4096 Dec 18 14:02 app
-rw-r--r-- 1 deploy deploy   20 Dec 18 14:02 notes.txt
";

const NGINX_STATUS: &str = "\
* nginx.service - A high performance web server and a reverse proxy server
     Loaded: loaded (/usr/lib/systemd/system/nginx.service; enabled; preset: enabled)
     Active: active (running) since Sun 2026-12-20 08:00:00 UTC; 2h ago
   Main PID: 812 (nginx)
";

pub(super) fn demo_commands() -> Vec<(&'static str, CannedOutput)> {
    vec![
        ("uptime", CannedOutput::stdout(UPTIME)),
        ("df -h", CannedOutput::stdout(DF)),
        ("free -m", CannedOutput::stdout(FREE)),
        ("uname -a", CannedOutput::stdout(UNAME)),
        ("ls", CannedOutput::stdout("app  notes.txt\n")),
        ("ls -la", CannedOutput::stdout(LS_LA)),
        (
            "id",
            CannedOutput::stdout("uid=1000(deploy) gid=1000(deploy) groups=1000(deploy)\n"),
        ),
        ("systemctl status nginx", CannedOutput::stdout(NGINX_STATUS)),
        (STDERR_COMMAND, CannedOutput::stderr("moorline-err\n", 0)),
        (
            BIG_OUTPUT_COMMAND,
            CannedOutput::stdout("a".repeat(BIG_OUTPUT_BYTES)),
        ),
    ]
}
