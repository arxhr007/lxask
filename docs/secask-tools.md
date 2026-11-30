# The SecAsk tool catalogue

Every tool `lxask sec` knows: **177** across 12 categories, plus 10 multi-step workflows. Each record carries documented flags, per-distribution install package names, worked examples and common errors with their fixes — the details are in [secask/tools/](../secask/tools), one file per category; `lxask sec --tool NAME` prints one record.

## Reconnaissance (16)

| tool | what it is |
|---|---|
| `amass` | In-depth attack surface mapping and asset discovery. |
| `arp-scan` | Discovers live hosts on the local network by sending ARP requests — works even when ICMP/ping is blocked. |
| `assetfinder` | Minimal passive subdomain and related-domain finder. |
| `dnsenum` | Classic DNS enumeration: zone transfers, brute-force subdomains, Google scraping, reverse lookup of netblocks. |
| `dnsrecon` | DNS enumeration: zone transfers, standard records, brute-force subdomains, Google/Bing/CRT scraping. |
| `hping3` | Crafts and sends custom TCP/UDP/ICMP packets: firewall probing, traceroute with arbitrary protocols, port scanning and stress testing. |
| `httpx` | Fast multi-purpose HTTP prober. |
| `masscan` | Very fast TCP port scanner that transmits raw packets asynchronously. |
| `naabu` | Fast port scanner written in Go, designed for reliable SYN/connect scanning of many hosts. |
| `netdiscover` | Active/passive ARP host discovery: live table of MACs, IPs and vendors on the local network. |
| `nmap` | Network exploration and port scanner. |
| `onesixtyone` | Very fast SNMP scanner: sweeps networks for SNMP responders and guesses community strings from a list. |
| `rustscan` | Fast port scanner written in Rust, designed to pipe results into nmap. |
| `snmpwalk` | Net-SNMP's MIB browser: walks the SNMP tree of a device dumping interfaces, processes, users, shares and routing depending on the device. |
| `subfinder` | Fast passive subdomain discovery tool. |
| `sublist3r` | Passive subdomain enumeration through search engines and certificate transparency sources, with an optional brute-force module. |

## Web testing (20)

| tool | what it is |
|---|---|
| `arjun` | HTTP parameter discovery: probes a wordlist of parameter names and keeps the ones that change the response. |
| `burpsuite` | Interactive web application security testing platform. |
| `commix` | Command injection exploitation tool: detects and exploits OS command injection in parameters, cookies and headers. |
| `dalfox` | Fast parameter analysis and XSS scanner: finds reflected injection points and verifies them with payloads. |
| `dirsearch` | Fast threaded web path brute-forcer: directories, files and backups, with extension expansion and recursive scanning. |
| `feroxbuster` | Recursive content discovery tool written in Rust. |
| `ffuf` | Fast web fuzzer. |
| `gobuster` | Brute-forces paths and objects on web servers and DNS. |
| `katana` | ProjectDiscovery's fast crawler: spiders pages, forms and JavaScript files to map an application's attack surface and feed other tools. |
| `nikto` | Web server scanner. |
| `nuclei` | Fast vulnerability scanner driven by YAML templates from ProjectDiscovery. |
| `sqlmap` | Automatic SQL injection and database takeover tool. |
| `testssl` | TLS/SSL configuration tester: protocol versions, cipher suites, certificate problems and the named vulnerabilities (heartbleed, POODLE, logjam...). |
| `wafw00f` | Identifies the web application firewall protecting a site from its responses — reconnaissance before crafting payloads. |
| `wapiti` | Black-box web vulnerability scanner: injects payloads into forms and parameters looking for XSS, SQLi, file inclusion and more. |
| `wfuzz` | The classic web fuzzer: replaces the FUZZ keyword anywhere in a request (path, headers, POST data) with wordlist entries and filters responses by code/length. |
| `whatweb` | Web technology identifier. |
| `wpscan` | WordPress security scanner: enumerates plugins, themes and users, and checks them against the WPVulnDB vulnerability database. |
| `xsstrike` | Advanced XSS detection suite: crawls, fuzzes parameters, analyzes reflections and generates context-aware payloads. |
| `zaproxy` | Free web application security scanner and proxy. |

## Wireless (15)

| tool | what it is |
|---|---|
| `aircrack-ng` | WiFi security auditing suite. |
| `aireplay-ng` | aircrack-ng suite packet injector: deauthentication and traffic generation for authorized wireless testing. |
| `airgeddon` | Menu-driven wireless auditing bash framework: wraps airmon-ng, airodump-ng, aireplay-ng, hashcat and Evil Twin components into guided workflows. |
| `airmon-ng` | aircrack-ng suite helper: enables and disables monitor mode on wireless interfaces, and lists or kills interfering processes. |
| `airodump-ng` | aircrack-ng suite packet capture: lists wireless networks and clients, and writes handshake/IV captures for cracking. |
| `bettercap` | Network attack and monitoring framework. |
| `bully` | Alternative WPS PIN brute-forcer: faster and more tolerant of bad drivers than reaver in some setups. |
| `cowpatty` | Offline WPA-PSK dictionary cracker: cracks the 4-way handshake capture, with precomputed-hash support via genpmk. |
| `hcxpcapngtool` | Converts captured WiFi traffic (pcapng/pcap) into hashcat/john formats, extracting PMKID and WPA handshakes. |
| `kismet` | Wireless network detector and intrusion detection system. |
| `mdk4` | Wireless attack toolkit with modes per letter: deauthentication (d), beacon flooding (b), authentication flooding (a), EAPOL and more. |
| `pixiewps` | Offline Pixie Dust attack against WPS: recovers the PIN from captured nonces in seconds when the AP generates them badly. |
| `reaver` | Brute-forces the WPS PIN of an access point to recover the WPA passphrase, with built-in Pixie Dust support via -K. |
| `wifiphisher` | Rogue access point framework for WiFi phishing: clones a target network, deauths clients and serves captive-portal phishing pages. |
| `wifite` | Automated wireless attack tool for authorized auditing. |

## Password auditing (13)

| tool | what it is |
|---|---|
| `cewl` | Custom wordlist generator. |
| `crunch` | Wordlist generator: produces every combination within a length range and charset or pattern, streamed to stdout or a file. |
| `fcrackzip` | Small ZIP password cracker: dictionary or brute-force search, verifying candidates by actually unzipping. |
| `hashcat` | Advanced password recovery tool. |
| `hashid` | Identifies the algorithm of an unknown hash from its format — the first step before choosing a hashcat -m mode. |
| `hydra` | Network login cracker. |
| `john` | Classic password cracker. |
| `medusa` | Parallel login brute-forcer for many protocols: ssh, ftp, http, smb, rdp, mysql... |
| `ncrack` | Nmap project's network authentication cracker: times its attempts carefully to avoid lockouts. |
| `nth` | Identifies hash types and prints the matching hashcat mode and john format — the hashid alternative with friendlier output. |
| `pdfcrack` | Password recovery for encrypted PDF files: dictionary attacks and charset brute force against the document key. |
| `unshadow` | John the Ripper helper: combines /etc/passwd and /etc/shadow into one file john can crack directly. |
| `zip2john` | John the Ripper helper: extracts a crackable hash from an encrypted zip archive. |

## Active Directory (16)

| tool | what it is |
|---|---|
| `bloodhound-python` | Active Directory data collector for BloodHound: dumps users, groups, computers, sessions and ACLs into JSON ingest files. |
| `certipy-ad` | Active Directory Certificate Services (ADCS) enumeration and abuse: finds vulnerable certificate templates (ESC1-ESC16) and requests certificates. |
| `crackmapexec` | The original network exploitation tool netexec forked from. |
| `enum4linux-ng` | SMB/RPC reconnaissance against Windows and Samba hosts: users, groups, shares, password policy, OS information. |
| `evil-winrm` | Interactive WinRM shell for post-exploitation with valid credentials, with upload/download and powershell script loading. |
| `impacket-GetNPUsers` | AS-REP roasting: harvests crackable hashes from accounts with Kerberos pre-authentication disabled. |
| `impacket-GetUserSPNs` | Kerberoasting: requests service tickets for accounts with SPNs and writes them in hashcat/john-crackable format. |
| `impacket-ntlmrelayx` | Relays captured NTLM authentication to other hosts. |
| `impacket-psexec` | Remote command execution on Windows through SMB service creation, PSEXEC-style. |
| `impacket-secretsdump` | Dumps credentials: SAM/LSA secrets from registry hives or a live machine, and NTDS.dit domain hashes over DRSUAPI. |
| `impacket-wmiexec` | Remote command execution over WMI. |
| `mitm6` | IPv6 man-in-the-middle: answers DHCPv6 queries in IPv4-first Windows networks and coerces authentication toward ntlmrelayx. |
| `nxc` | Network exploitation Swiss army knife (the maintained crackmapexec successor): sprays credentials over smb/winrm/ssh/ldap/mssql, runs modules, executes commands and dumps secrets. |
| `responder` | Poisoner for LLMNR/NBT-NS/mDNS in Windows networks: answers broadcast name queries and captures or relays the resulting NTLM hashes. |
| `smbclient` | The Samba project's own SMB client: ftp-style access to Windows shares, anonymous share listing. |
| `smbmap` | SMB share enumerator: lists shares and permissions, reads contents recursively, uploads/downloads files, executes commands. |

## Exploitation (11)

| tool | what it is |
|---|---|
| `ROPgadget` | Gadget finder for ROP/JOP chains. |
| `checksec` | Binary security property checker. |
| `linpeas` | The Linux half of PEASS-ng: a shell script run on the target that hunts privilege-escalation paths — suid binaries, cron, writable files, creds, kernel version. |
| `msfconsole` | Penetration testing framework. |
| `msfvenom` | Metasploit's payload generator. |
| `powershell-empire` | Post-exploitation C2 framework: a server plus agents with modules for credential access, lateral movement and persistence on Windows targets. |
| `pspy` | Unprivileged process monitor: watches processes and cron jobs firing on a Linux box without root, spotting commands other users (and root timers) run. |
| `pwn` | CTF and exploit development library for Python. |
| `routersploit` | Metasploit-style exploitation framework aimed at embedded devices: routers, cameras and IoT with credential checkers and exploits. |
| `searchsploit` | Command-line search of the local Exploit-DB archive. |
| `sliver-server` | Bishop Fox's cross-platform C2 framework: generates implants for Windows/Linux/macOS communicating over mTLS, DNS, HTTP or WireGuard. |

## Pivoting and tunneling (7)

| tool | what it is |
|---|---|
| `chisel` | Fast TCP/UDP tunnel over HTTP with SSH-style forwarding. |
| `ligolo-agent` | Runs on the compromised pivot host: connects back to ligolo-proxy and joins the tun mesh so the operator routes through the target network. |
| `ligolo-proxy` | The operator side of ligolo-ng: a tun-interface pivoting server. |
| `ncat` | Nmap project's netcat: listeners, clients, SSL, connection brokering. |
| `proxychains4` | Forces any program's TCP connections through SOCKS/HTTP proxies. |
| `socat` | The relay swiss knife: bidirectional byte pipes between any two addresses. |
| `sshuttle` | Poor man's VPN over SSH: routes chosen subnets through a remote SSH host with no server-side setup beyond python. |

## Forensics (19)

| tool | what it is |
|---|---|
| `autopsy` | GUI digital forensics platform built on The Sleuth Kit. |
| `bulk_extractor` | Scans a disk image for features — emails, URLs, credit cards, exif, keys — without parsing the filesystem, finding data in slack space too. |
| `chainsaw` | Fast Windows event log (EVTX) hunter: searches .evtx files with sigma rules and built-in detection logic for forensic artefacts. |
| `dc3dd` | Forensic dd replacement from DoD Cyber Crime Center: images disks with on-the-fly hashing, split outputs and verification logging. |
| `exiftool` | Metadata reader and writer. |
| `fls` | Filesystem forensic analysis toolkit. |
| `foremost` | File carver. |
| `icat` | Sleuth Kit: outputs the content of a file in a disk image by its inode number, including deleted files. |
| `log2timeline.py` | Super timeline creation tool. |
| `mmls` | Sleuth Kit: displays the partition layout of a disk image, including sector offsets needed by the other TSK tools. |
| `olevba` | oletools' macro analyzer: extracts VBA macros from Office documents and flags suspicious keywords — auto-execution, shell, download, obfuscation. |
| `photorec` | Interactive file carving companion to testdisk: recovers files by signature even from reformatted or corrupted filesystems. |
| `psort.py` | Plaso's timeline post-processor: filters, sorts and exports .plaso storage files to CSV, JSON lines and other formats. |
| `scalpel` | Fast file carver. |
| `ssdeep` | Fuzzy hashing: computes context-triggered piecewise hashes and scores file similarity — the standard tool for matching near-identical malware or documents. |
| `steghide` | Steganography in JPEG/BMP/WAV/AU: hides data with a passphrase and extracts embedded payloads — a CTF and forensics staple. |
| `testdisk` | Interactive partition recovery: rebuilds lost partition tables, undeletes files on FAT/NTFS/ext filesystems and repairs boot sectors. |
| `tsk_recover` | Sleuth Kit: extracts all files from a disk image, including unallocated/deleted content, into a directory tree. |
| `vol` | Memory forensics framework. |

## Reverse engineering (14)

| tool | what it is |
|---|---|
| `analyzeHeadless` | Ghidra's command-line batch analyzer. |
| `apktool` | Reverse-engineers Android APKs: decodes resources and disassembles dex to smali, and rebuilds modified APKs. |
| `binwalk` | Firmware analysis tool. |
| `cutter` | GUI for radare2. |
| `d2j-dex2jar` | Converts Android APK/DEX bytecode into a standard JAR so Java decompilers and analysis tools can read it. |
| `diec` | File type and packer/protector identifier. |
| `gdb` | The GNU debugger. |
| `ghidra` | NSA's software reverse engineering suite. |
| `jadx` | Dex-to-Java decompiler: reads APKs and dex files straight into readable Java source, on the CLI or in jadx-gui. |
| `rabin2` | radare2's binary information tool: headers, imports, exports, strings, sections and entry points without starting the full radare2 shell. |
| `radare2` | Portable reverse engineering framework. |
| `rizin` | The maintained radare2 fork: interactive disassembler with analysis, debugging and the rz- family of binary inspection tools (rz-bin, rz-asm, rz-diff...). |
| `upx` | Executable packer/compressor. |
| `yara` | Pattern matching for malware researchers. |

## Network analysis (11)

| tool | what it is |
|---|---|
| `capinfos` | Wireshark suite utility: prints metadata about capture files â€” format, packet count, duration, interfaces, statistics. |
| `ettercap` | The classic man-in-the-middle suite: ARP poisoning, traffic sniffing with protocol dissectors, and active content injection through etterfilter scripts. |
| `macchanger` | Changes a network interface's MAC address — for avoiding MAC filtering or blending into a network. |
| `mitmdump` | The scripted/headless half of mitmproxy: intercepts and logs HTTP traffic without the interactive console. |
| `mitmproxy` | Interactive HTTPS-intercepting proxy: inspect, modify and replay HTTP/1, HTTP/2 and WebSocket traffic. |
| `ngrep` | Network grep: matches regexes against live or captured packet payloads — quick credential and content spotting without wireshark. |
| `suricata` | Network IDS/IPS. |
| `tcpdump` | Classic command-line packet capture. |
| `tshark` | Terminal version of Wireshark. |
| `wireshark` | The standard graphical network protocol analyzer. |
| `zeek` | Network security monitor. |

## OSINT (9)

| tool | what it is |
|---|---|
| `h8mail` | Email breach hunting: searches public and configured breach sources for target emails, printing plaintext and hashed password exposure. |
| `instaloader` | Instagram OSINT: downloads posts, stories, highlights and metadata of public or followed profiles. |
| `maigret` | Username OSINT across thousands of sites. |
| `metagoofil` | Document metadata harvesting: downloads public documents of a target domain and extracts users, emails, software versions and paths. |
| `sherlock` | Username search across hundreds of social networks and sites. |
| `sn0int` | Semi-automatic OSINT framework: an interactive workspace with modules for certificates, domains, urls and social media collection. |
| `spiderfoot` | Automated OSINT collection platform. |
| `subjack` | Subdomain takeover detection: checks discovered subdomains against fingerprints of unclaimed cloud services. |
| `theHarvester` | OSINT gathering for domains. |

## Support utilities (26)

| tool | what it is |
|---|---|
| `awk` | Field-oriented text processing. |
| `cat` | Prints file contents; concatenates several files, e.g. |
| `curl` | Transfers data over HTTP and many other protocols. |
| `cut` | Cuts columns out of lines by delimiter or position — a simpler awk for uniform data like CSV tool output. |
| `file` | Identifies file types by examining magic bytes and structure rather than extension. |
| `grep` | Searches text for lines matching a pattern. |
| `head` | Prints the first lines of input. |
| `ip` | Network interface and routing configuration: addresses, links, routes. |
| `less` | Terminal pager for reading long output: binary analysis listings, scan results, logs. |
| `ltrace` | Library call tracer. |
| `nm` | Lists symbols of object files and executables. |
| `objdump` | Disassembler and binary object inspector. |
| `python3` | The Python 3 interpreter. |
| `readelf` | Examines ELF binaries: headers, sections, symbols, program segments, dynamic dependencies and security-relevant flags, without executing anything. |
| `sed` | Stream editor. |
| `sha256sum` | Computes SHA-256 checksums. |
| `sort` | Sorts lines of text. |
| `ss` | Inspects sockets: listening ports, established connections, and the processes behind them. |
| `strace` | System call tracer. |
| `strings` | Extracts printable character sequences from binary files. |
| `sudo` | Runs a command as another user, usually root. |
| `tail` | Prints the last lines of input; -f follows a growing file, standard for watching live logs during a test. |
| `uniq` | Filters repeated adjacent lines. |
| `wc` | Counts lines, words and bytes. |
| `wget` | Downloads files over HTTP/HTTPS/FTP. |
| `xxd` | Hex dump tool. |

## Workflows

Multi-step recipes the retriever matches against broader requests:

- **statically analyze a suspicious binary without executing it** — investigate an unknown or suspicious ELF or PE file safely, never running it
- **analyze a network capture file** — investigate a PCAP for interesting traffic, credentials, DNS and files
- **enumerate subdomains of a domain** — discover the attack surface of a domain, passively first
- **enumerate a web application's content** — map hidden paths and files of a web server during authorized testing
- **crack password hashes** — recover passwords from captured or dumped hashes in authorized audits
- **investigate a Linux memory dump** — find processes, persistence and artifacts in captured memory with Volatility 3
- **carve and examine files from a disk image** — recover evidence files from a forensic disk image
- **scan a network for open ports and services** — map hosts and services of an authorized network
- **triage a Windows memory dump for persistence** — find persistence mechanisms in Windows memory with Volatility 3
- **prepare exploit development for a binary** — assess exploitability and gather exploitation primitives for CTF/authorized research
