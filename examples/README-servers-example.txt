Crosspatch example servers
============================

A made-up small data center for trying the Servers tab without real servers.

Files in this folder
  example-servers.vsdx / .diagram   the drawing (two pages): open it from the File tab, or use File > From Template > Example servers.
  example-servers-inventory.csv     what a vCenter or CMDB export says about the same machines: paste it into Servers > Server Drift.
  example-host-linux.txt            what a Linux web server printed: paste into Servers > Read a Host.
  example-host-windows.txt          what a Windows domain controller printed: paste into Servers > Read a Host.
  (No files needed: the Read a Host and Server Drift windows have "Try the example" buttons that fill their boxes.)

Things to try
  Host Capacity           esx2: its virtual machines add up to 272 GB of memory on a 256 GB host (flagged). The prod cluster cannot lose esx1 (48 GB free on the
                          others, 104 GB to move) or esx2 (216 GB free, 272 GB to move); it could lose esx3. The DR host is a cluster of one, so no spare;
                          orphan01 is on no host; tools01 is drawn away from its host but says Host = esx3.
  Dependencies            choose db01: what stops if it fails (app01, app02, web01, web02, lb01, report01...); choose san01: the whole chain above it, and backup01.
                          Order: dc01 and san01 first, then db01, app01, web01, lb01 last, and the other way for a shut-down. report01 and batch01 need each other:
                          a circle, so there is no start-up order until one of them is changed; monitor01 needs "ghost-queue", which is not drawn (listed as a name
                          that matches nothing). The line from web01 to cache01 is the Depends On line role.
  Server Drift            paste example-servers-inventory.csv: orphan01 is drawn and not in the inventory; app07 and pilot01 are in the inventory and not drawn (the
                          window can draw them); app01 has 64 GB drawn and 32 GB in the inventory; web02's address differs.
  Read a Host             click a host, then paste example-host-linux.txt: its name, addresses, CPUs, memory, disks, services and containers fill in. Or with nothing
                          selected, to add a new host. Try example-host-windows.txt the same way. A password typed in the paste would never be kept.
