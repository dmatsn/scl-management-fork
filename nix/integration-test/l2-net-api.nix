# SPDX-License-Identifier: GPL-2.0-only
_:

let
  nodeL2ServiceOptions = {
    enable = true;
    openFirewall = true;
    logLevel = "DEBUG";
    vlanGatewayInterfaceName = "eth1"; # eth1 connects the VMs with each other, see the docs of virtualisation.vlans.
  };
in

{
  name = "node-l2-net-api-integration-test";

  nodes = {
    machineA = { ... }: {
      services.scl.node-l2-net-api = nodeL2ServiceOptions;
    };

    machineB = { ... }: {
      services.scl.node-l2-net-api = nodeL2ServiceOptions;
    };
  };

  testScript = ''
    # Helpers.

    def netns_exists(machine, netns) -> bool:
      return netns in machine.succeed("ip netns")

    def interface_exists(machine, netns, interface) -> bool:
      if netns is None:
        return interface in machine.succeed("ip a")
      else:
        return interface in machine.succeed(f"ip -netns {netns} a")

    # Start all VMs, wait for services.

    start_all()

    print("Wait for required systemd services")
    machines = [ machineA, machineB ]
    for machine in machines:
      machine.wait_for_unit("multi-user.target")

    print("Wait until Node L2 Net API services are up")
    for machine in machines:
      machine.wait_for_open_port(9000)

    # Create resources via API.

    curl = "curl -o /dev/null -s -w \"%{http_code}\n\""
    post = "-X POST -H 'Content-Type: application/json'"

    print("Create VLAN 3000 on both machines")
    for machine in machines:
      status = machine.execute(f"{curl} {post} http://127.0.0.1:9000/net/l2/v1/vlans -d 3000")
      assert "200" in status[1]

    print("Create tap interface tap123 on both machines")
    request_body = "{ \"tap_name\": \"tap123\" }";
    for machine in machines:
      status = machine.execute(f"{curl} {post} http://127.0.0.1:9000/net/l2/v1/vlans/3000/dev -d '{request_body}'")
      assert "200" in status[1]

    # Check expected network infastructure on machineA.

    print("Verify that the network namespace was created")
    assert netns_exists(machineA, "net-3000") is True

    print("Verify that dedicated VLAN interface was created")
    assert interface_exists(machineA, "net-3000", "eth1.3000") is True

    print("Verify that bridge was created")
    assert interface_exists(machineA, "net-3000", "br-3000") is True

    print("Verify that tap123 was created")
    assert interface_exists(machineA, "net-3000", "tap123") is True

    # Check connectivity of VLAN members.

    print("Assign IP addresses to bridges for ping testing")
    machineA.succeed("ip -netns net-3000 address add 192.168.10.4/24 dev br-3000")
    machineB.succeed("ip -netns net-3000 address add 192.168.10.8/24 dev br-3000")

    print("Verify that bridges on different machines can communicate")
    machineA.succeed("ip netns exec net-3000 ping -c 1 192.168.10.8")
    machineB.succeed("ip netns exec net-3000 ping -c 1 192.168.10.4")

    # Tear down resources via API.

    print("Delete tap interface tap123 on both machines")
    for machine in machines:
      status = machine.execute(f"{curl} -X DELETE http://127.0.0.1:9000/net/l2/v1/vlans/3000/dev/tap123")
      assert "200" in status[1]

    print("Verify that tap123 was deleted")
    assert interface_exists(machineA, "net-3000", "tap123") is False

    print("Delete VLAN 3000 on both machines")
    for machine in machines:
      status = machine.execute(f"{curl} -X DELETE http://127.0.0.1:9000/net/l2/v1/vlans/3000")
      assert "200" in status[1]

    print("Verify that the network namepsace was deleted")
    assert netns_exists(machineA, "net-3000") is False
  '';
}
