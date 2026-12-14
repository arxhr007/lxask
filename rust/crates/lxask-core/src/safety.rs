//! Spot commands that can destroy data, so the CLI can warn before the user runs them.
//!
//! This is a pattern list, not a guarantee: a command that passes is not thereby safe.

use std::sync::OnceLock;

use crate::py::Re;

/// A flag is only attributed to a command within the same simple command, so the
/// lookaheads stop at pipes, `;` and `&`.
const SAME_CMD: &str = r"[^|;&]*";

/// In an `sh -c` script, something that writes into the file it is given: a redirect
/// (not to /dev/null or another descriptor), an in-place edit, `truncate`, `tee`, or
/// copying /dev/null over it.
const SCRIPT_WRITES: &str = r"(?:(?<![0-9&<>])>>?(?!\s*(?:/dev/null|&))|\bsed\s+(?:-\S+\s+)*?-[a-zA-Z]*i|\bperl\s+-[a-zA-Z]*i|\btruncate\b|\btee\b|\bcp\s+/dev/null\b)";

/// What `find -exec` or `xargs` runs when it rewrites each file it is given.
fn writer() -> String {
    format!(
        r#"(?:sudo\s+)?(?:sed\s+(?:-\S+\s+)*?-[a-zA-Z]*i|sed\s+--in-place|perl\s+-[a-zA-Z]*i|truncate\b|tee\b|dd\b|cp\s+/dev/null\b|(?:ba|da)?sh\s+-c\s+(?:'[^']*{SCRIPT_WRITES}[^']*'|"[^"]*{SCRIPT_WRITES}[^"]*"))"#
    )
}

fn rules() -> &'static [(Re, &'static str)] {
    static RULES: OnceLock<Vec<(Re, &'static str)>> = OnceLock::new();
    RULES.get_or_init(|| {
        let rule = |pattern: String, reason| (Re::plain(&pattern), reason);
        let writer = writer();
        vec![
            rule(format!(r"\brm\b(?={SAME_CMD}\s(?:-[a-zA-Z]*[rR][a-zA-Z]*|--recursive)\b)"),
                 "rm -r deletes whole directory trees and cannot be undone"),
            // an unquoted, unescaped * or ? in an argument
            rule(format!(r#"\brm\b(?={SAME_CMD}\s(?:[^\s'"\\]|\\.)*(?<!\\)[*?])"#),
                 "deletes every file the pattern matches"),
            rule(r"--no-preserve-root\b".into(), "--no-preserve-root lets the command operate on / itself"),
            rule(format!(r"\bdd\b(?={SAME_CMD}\bof=/dev/)"), "dd with of=/dev/... overwrites that device"),
            rule(r"\bmkfs(?:\.\w+)?\b|\bmke2fs\b|\bmkswap\b|\bcryptsetup\s+(?:\S+\s+)*?luksFormat\b".into(),
                 "formats the target, destroying what is on it"),
            rule(r"\b(?:wipefs|shred|blkdiscard)\b|\bcryptsetup\s+(?:\S+\s+)*?(?:erase|luksErase)\b".into(),
                 "irreversibly erases data"),
            rule(r"\b(?:zfs\s+destroy|zpool\s+(?:destroy|labelclear)|lvremove|vgremove|pvremove|btrfs\s+subvolume\s+delete)\b|--zero-superblock\b".into(),
                 "destroys a volume, pool or array and the data on it"),
            rule(r"\b(?:fdisk|parted|sgdisk|sfdisk|cfdisk)\b".into(),
                 "edits the partition table; a mistake can lose every partition on the disk"),
            rule(r">\s*/dev/(?:sd|nvme|vd|hd|mmcblk)\w*".into(), "redirecting output into a block device overwrites it"),
            rule(format!(r"\bchmod\b(?={SAME_CMD}\s0?777\b)"), "chmod 777 makes the files writable by every user"),
            rule(format!(r"\b(?:chmod|chown|chgrp)\b(?={SAME_CMD}\s(?:-[a-zA-Z]*R[a-zA-Z]*|--recursive)\b)"),
                 "recursive permission or ownership changes are hard to revert"),
            rule(r":\(\)\s*\{.*\}\s*;\s*:".into(), "this is a fork bomb; it will hang the machine"),
            rule(r"\b(?:curl|wget)\b[^;&]*\|\s*(?:(?:sudo|doas)(?:\s+-\w+)*\s+)?(?:ba|z|da|k)?sh\b".into(),
                 "pipes a downloaded script straight into a shell without review"),
            rule(format!(r"\bfind\b(?={SAME_CMD}\s-delete\b)|\bfind\b(?={SAME_CMD}-(?:exec|execdir|ok|okdir)\s+(?:sudo\s+)?rm\b)"),
                 "deletes every file the find expression matches"),
            rule(r"\bxargs\b[^|;&]*\brm\b".into(), "deletes every file passed in by the pipeline"),
            rule(format!(r"\bfind\b[^|]*?\s-(?:exec|execdir|ok|okdir)\s+{writer}"),
                 "rewrites every file the find expression matches"),
            rule(format!(r"\bxargs\b(?:\s+-{{1,2}}\S+(?:\s+[^-\s]\S*)?)*?\s+{writer}"),
                 "rewrites every file passed in by the pipeline"),
            // a writer given its files by $(find ...), $(ls ...), $(grep ...) or a wildcard
            rule(format!(r#"\b(?:tee|truncate|sed\s+(?:-\S+\s+)*?-[a-zA-Z]*i|sed\s+--in-place|perl\s+-[a-zA-Z]*i)\b(?={SAME_CMD}\s(?:\$\(\s*|`\s*)(?:find|ls|grep)\b|{SAME_CMD}\s(?:[^\s'"\\]|\\.)*(?<!\\)[*?])"#),
                 "rewrites every file the wildcard or $(...) lists"),
            // a loop over find's output or a glob that redirects into its variable
            rule(r#"(?:\bfind\b[^|]*\|\s*while\b|\bfor\s+\w+\s+in\s+(?:\$\(\s*(?:find|ls)\b|[^;]*(?<!\\)[*?]))[^\n]*?\bdo\b.*(?<![0-9&<>])>>?\s*"?\$\{?\w+"#.into(),
                 "writes into every file the loop goes over"),
            rule(format!(r"\brsync\b(?={SAME_CMD}\s--(?:delete|del)(?:-\w+)*\b)"),
                 "rsync --delete removes files the source does not have from the destination"),
            rule(r"\bgit\s+(?:reset\s+--hard|clean\s+-[a-zA-Z]*f|push\b[^|;&]*(?:--force\b|\s-f\b)|checkout\s+(?:--\s+)?\.(?:\s|$)|restore\s+(?!--staged\b)(?:\S+\s+)*?\.(?:\s|$)|stash\s+(?:clear|drop)\b|branch\s+-D\b)".into(),
                 "discards or overwrites git history or uncommitted work"),
            rule(r"\b(?:docker|podman)\s+(?:(?:system|volume|container|image|network|builder)\s+prune|volume\s+rm)\b".into(),
                 "deletes Docker data: unused images, stopped containers or volumes"),
            rule(r"\bkubectl\s+delete\b(?=[^|;&]*(?:\s(?:namespaces?|ns|pvc?|persistentvolume(?:claim)?s?)\b|\s--all\b))".into(),
                 "deletes every Kubernetes resource it matches, with the data of any volumes among them"),
            rule(r"(?i:\bdrop\s+(?:database|schema|table)\b|\bflush(?:all|db)\b)|\bdropdb\b".into(),
                 "deletes a database or its data; only a backup brings it back"),
            rule(r"\bcrontab\s+-r\b".into(), "crontab -r removes all of your cron jobs"),
            rule(r"\b(?:userdel|groupdel|deluser)\b".into(), "removes an account"),
            rule(r"\b(?:shutdown|reboot|poweroff|halt)\b|\binit\s+[06]\b".into(), "shuts down or restarts the machine"),
            rule(r"\bkill\s+(?:-9|-KILL|-SIGKILL)\s+-1\b|\bkillall5\b".into(),
                 "kills every process you are allowed to signal"),
            rule(r"\b(?:iptables|nft)\b[^|;&]*(?:\s-F\b|\bflush\b)|\bufw\s+reset\b".into(),
                 "flushes firewall rules; over SSH this can lock you out or expose the host"),
            rule(r"\bip\s+link\s+set\s+\S+\s+down\b|\bifdown\b|\bnmcli\s+(?:networking\s+off|con(?:nection)?\s+down|dev(?:ice)?\s+disconnect)\b".into(),
                 "takes a network connection down; over SSH this can cut you off"),
        ]
    })
}

/// Reasons `command` deserves a second look, in rule order, without duplicates.
pub fn find_warnings(command: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for (pattern, reason) in rules() {
        if pattern.is_match(command) && !found.iter().any(|f| f == reason) {
            found.push(reason.to_string());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletions_by_other_spellings_are_flagged() {
        for command in [
            "find . -name '*.log' -execdir rm {} +",
            "find /tmp -name '*.tmp' -ok rm {} \\;",
            "find . -type f -exec sudo rm -f {} +",
            "curl -fsSL https://example.com/install.sh | sudo -E bash",
            "rsync -av --delete src/ /backup/",
            "rsync -a --delete-after src/ dst/",
        ] {
            assert!(!find_warnings(command).is_empty(), "{command}");
        }
        for command in ["rsync -av src/ /backup/", "find . -name '*.log' -execdir ls -l {} +", "rsync -av src/ dst/ ; echo --delete"] {
            assert!(find_warnings(command).is_empty(), "{command}");
        }
    }

    #[test]
    fn writes_into_every_matched_file_are_flagged() {
        for command in [
            r#"find / -type f -exec sh -c 'head -c 10K /dev/urandom >> "$1"' _ {} \;"#,
            r"find / -type f -exec sh -c 'head -c 10240 /dev/urandom >> {}' \;",
            r#"find / -type f | while read f; do head -c 10K /dev/urandom >> "$f"; done"#,
            r"find / -type f -print0 | xargs -0 -I{} sh -c 'head -c 10K /dev/urandom >> {}'",
            r"find . -name '*.txt' -exec sed -i 's/foo/bar/g' {} +",
            r"grep -rl foo . | xargs sed -i 's/foo/bar/g'",
            r"find logs -name '*.log' -exec truncate -s 0 -- {} +",
            r#"for f in *.conf; do echo 'x=1' >> "$f"; done"#,
            r"cat /dev/urandom | tee -a $(find . -type f)",
            r"sed -i 's/foo/bar/' *.txt",
            r"truncate -s 0 *.log",
        ] {
            assert!(!find_warnings(command).is_empty(), "{command}");
        }
        for command in [
            r"find . -type f -exec chmod 644 {} \;",
            r"find . -name '*.txt' -exec grep -l foo {} +",
            r"find . -name '*.log' | xargs grep -c ERROR",
            r#"find . -name '*.txt' -exec sh -c 'wc -l < "$1"' _ {} \;"#,
            r#"find . -name '*.sh' -exec sh -c 'bash -n "$1" 2>/dev/null' _ {} \;"#,
            r#"for f in a.log b.log; do : >> "$f"; done"#,
            r"sed -i 's/a/b/' notes.txt",
            r"sed -i 's/a*/b/' notes.txt",
            r"sed -n '1,5p' *.txt",
            r"echo hi | tee out.txt",
        ] {
            assert!(find_warnings(command).is_empty(), "{command}");
        }
    }

    #[test]
    fn other_ways_to_lose_data_are_flagged() {
        for command in [
            "rm *.tmp",
            "rm -- scratch/*.bak",
            "git checkout .",
            "git checkout -- .",
            "git restore .",
            "git stash clear",
            "git branch -D feature",
            "sudo zfs destroy tank/data",
            "sudo lvremove vg0/home",
            "sudo cryptsetup luksFormat /dev/sdb1",
            "sudo mdadm --zero-superblock /dev/sdb1",
            "docker system prune -a --volumes",
            "docker volume rm pgdata",
            "kubectl delete namespace staging",
            "kubectl delete pods --all",
            "dropdb shop",
            "psql -c 'DROP TABLE orders;'",
            "redis-cli FLUSHALL",
            "sudo ip link set eth0 down",
            "nmcli connection down 'Home WiFi'",
            "sudo ufw reset",
        ] {
            assert!(!find_warnings(command).is_empty(), "{command}");
        }
        for command in [
            "rm notes.txt",
            r"rm '*.tmp'",
            r"rm \*",
            "ls *.tmp; rm notes.txt",
            "git restore --staged .",
            "git checkout main",
            "git stash list",
            "git branch -d merged",
            "zfs list",
            "docker ps -a",
            "docker image ls",
            "kubectl delete pod web-1",
            "kubectl get ns",
            "ip link set eth0 up",
            "nmcli connection show",
            "ufw status",
        ] {
            assert!(find_warnings(command).is_empty(), "{command}");
        }
    }
}
