Crosspatch example network
============================

A made-up network of 27 devices for trying the app without pulling configs from real switches.

Files in this folder
  example-network.vsdx / .diagram   the drawing (four pages): open it from the File tab, or use File > From Template > Demo Templates > Example network.
  example-configs.txt               the running configs of every device: paste into Network > From Config.
  example-neighbors.txt             show cdp neighbors detail from core1 and acc-a1: paste into Network > From Neighbors.
  (No files needed: the From Neighbors and From Config windows have a "Try the example network" button that fills both boxes.)

Things to try (Network tab unless said otherwise)
  Find Weak Points        finds dist4 and dc-sw2 (one uplink), acc-a5 and acc-b5 (one uplink), the lab island, a port used twice (dist3 Gi1/0/10).
  Trace Path              select acc-a1 and core1 (they are on different pages: the path goes through dist1 onto the core page).
                          Choose Path logic: Spanning tree to see the tree path (gray lines are blocked links); right-click a device > Device tools > Network devices > Set as spanning tree root to pick the root bridge.
  VLAN view               Network > Network Views > VLAN view on the first page: boxes for VLAN 10 Users, 20 Voice, 30 Servers and 40 Storage (the data center switches are only in 30 and 40).
                          To give your own switch its VLANs: right-click it > Device tools > Network devices > Add VLAN table and paste show vlan brief.
  Same device on two pages   the switches drawn on more than one page (dist1 to dist4, isp-edge) carry the same address on every page and count as one device;
                          dist4 is planted with a different address on the Building B page: any check starts with an amber "Check:" line about it.
                          To see the question, clear the IP address of one copy of dist1 and run Trace Path: it asks whether it is the same device (Yes copies the address, No makes them separate devices).
  Failure Test            select dist1 or core1 and see who loses the way to the internet.
  Resilience Map          page 1: Three tier; page 2 and 3: Three tier; page 4: Hub and spoke (br1 is bundled, br2 has one link, br3 has two unbundled links).
  IP Planner              range 10.0.0.0/16, block /24: the next free subnets after the ones the drawing uses.
  Config Lines            pick a device to get interface and description lines from the port names on its lines.
  From Config             paste example-configs.txt; tick "Leave out access ports" and/or type 1/1/* in "Only ports like" to focus on the links between switches.
  Routed trace            Trace Path > Path logic: Routed (routing tables) between dist1 and dist4: the core and distribution switches carry a Routing table, so it follows them (the mgmt network 10.255.0.0/24 is shared, so the packet goes straight over the cores).
  Reachability            with example-configs.txt pasted in From Config: from 10.10.1.50 to 10.20.4.20 (dist1 to dist4 through the cores, both ways);
                          from 10.10.1.50 to 8.8.8.8 stops at isp-edge (its next hop, 203.0.113.254, is not in the configs: the answer is "cannot be decided").
  Drift Check             with example-neighbors.txt pasted in From Neighbors: it reports the firewall on another port, rogue-sw (on the network, not drawn),
                          and a long list of drawn devices it was not given output about (only core1 and acc-a1 were pasted).
  Leave out access ports  in From Neighbors with both example texts in the boxes: tick "Leave out access ports" and the printer, phone, PC and badge reader
                          on acc-a1 disappear; "Only ports like 1/1/*" keeps only the uplink-module ports.
