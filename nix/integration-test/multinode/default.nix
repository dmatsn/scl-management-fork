# SPDX-License-Identifier: GPL-2.0-only
{ pkgs, ... }:

let

  # Node name definitions
  managementNode = "sclApiNode";
  clientNode = managementNode;
  imApiNode = managementNode;
  sclApiNode = managementNode;
  computeNode0 = "computeNode0";

  # Service port definitions
  jwtDispenserPort = 2000;
  imApiPort = 4000;
  nodeApiPort = 4004;
  sclApiPort = 8008;
  computeApiPort = 4242;
  l2NetApiPort = 9000;

  # Service URL definitions
  idmApiUrl = "http://${imApiNode}:${toString jwtDispenserPort}";
  imApiUrl = "https://${imApiNode}:${toString imApiPort}";
  computeNode0ApiUrl = "https://compute.${computeNode0}:${toString nodeApiPort}";
  netNode0ApiUrl = "https://network.${computeNode0}:${toString nodeApiPort}";
  sclApiUrl = "https://${sclApiNode}:${toString sclApiPort}";

  # Node definitions
  nodes =
    let
      # Set logLevel of all services at once.
      logLevel = "WARN";

      # Generate shared certificates
      certs = "${pkgs.callPackage ../../misc/generate-certificates { }}";

      # Common virtualization options of all commputeNodes
      virtualisationOptions = {
        cores = 2;
        memorySize = 2048;
        diskSize = 8192;
      };

      computeNodeModule = {
        services.scl.computeApi = {
          inherit logLevel;
          port = computeApiPort;
          enable = true;
        };

        services.scl.node-l2-net-api = {
          inherit logLevel;
          enable = true;
          port = l2NetApiPort;
          # eth1 connects the VMs with each other, see the docs of virtualisation.vlans.
          vlanGatewayInterfaceName = "eth1";
        };
      };

    in
    {
      ${managementNode} = { nodes, ... }: {
        programs.scl.sclctl = {
          enable = true;
          sclApiUrl = "${sclApiUrl}/api/v1";
          tls.caCertFile = "${certs}/ca.crt";
          tls.crlFile = "${certs}/ca.crl";
          tls.clientCertFile = "${certs}/sclctl.crt";
          tls.clientKeyFile = "${certs}/sclctl.key";
        };

        networking.extraHosts = ''
          ${nodes.${computeNode0}.networking.primaryIPAddress} network.${computeNode0}
          ${nodes.${computeNode0}.networking.primaryIPAddress} compute.${computeNode0}
        '';

        # Terraform settings
        security.pki.certificateFiles = [ "${certs}/ca.crt" ];
        environment = {
          systemPackages = with pkgs; [
            scl.tf-provider
            terraform
            # Test VM SSH access
            sshpass
          ];
          variables."SCL_TF_PROVIDER_API_URL" = imApiUrl;
        };

        # Enable ssh access
        users.users.root.hashedPasswordFile = "${pkgs.writeText "hashed-password.root" ""}";
        services.openssh = {
          enable = true;
          settings.PermitRootLogin = "yes";
          extraConfig = ''
            PermitEmptyPasswords yes
          '';
        };
        security.pam.services.sshd.allowNullPassword = true;

        services.openapi-proxy.services.im-api = {
          inherit logLevel;
          ip = "0.0.0.0";
          port = imApiPort;
          openFirewall = true;
          jwtAuth = {
            enable = true;
            jwksUri = "${idmApiUrl}/jwk_set";
          };
          serverTls = {
            caFile = "${certs}/ca.crt";
            certFile = "${certs}/openapi-proxy-server.crt";
            keyFile = "${certs}/openapi-proxy-server.key";
          };
          backends = [{
            matchingPatterns = [ "*" ];
            openApiFile = pkgs.scl.ima-openapi;
            uri = sclApiUrl;
            clientTls = {
              caFile = "${certs}/ca.crt";
              certFile = "${certs}/openapi-proxy.crt";
              keyFile = "${certs}/openapi-proxy.key";
            };
          }];

        };

        # JWT Dispenser is used to mock keycloak.
        services.jwt-dispenser = {
          enable = true;
          ip = "0.0.0.0";
          port = jwtDispenserPort;
          openFirewall = true;
        };

        services.scl.singlenode = {
          inherit certs logLevel;
          enable = true;
          api.openFirewall = true;
          api.url = sclApiNode;
          # L3 controller still needs to be executed on ONE of the compute nodes
          l3-net-ctrl.enable = false;
          # local-vol-ctrl without network storage volumes is not designed for multinode setups
          vol-ctrl.enable = false;
        };

        virtualisation.forwardPorts = [
          { from = "host"; host.port = 2222; guest.port = 22; }
        ];
      };

      ${computeNode0} = { config, ... }: {
        imports = [ computeNodeModule ];

        environment.systemPackages = with pkgs; [
          curl
          iproute2
        ];

        services.openapi-proxy.services.node-api = {
          inherit logLevel;
          ip = "0.0.0.0";
          port = nodeApiPort;
          openFirewall = true;
          jwtAuth = {
            enable = true;
            jwksUri = "${idmApiUrl}/jwk_set";
          };
          backends = [
            {
              matchingPatterns = [ "compute.${computeNode0}" ];
              openApiFile = pkgs.scl.computeOpenApi;
              uri = "http://localhost:${toString computeApiPort}";
            }
            {
              matchingPatterns = [ "network.${computeNode0}" ];
              openApiFile = pkgs.scl.l2NetOpenApi;
              uri = "http://localhost:${toString l2NetApiPort}";
            }
          ];
          serverTls = {
            caFile = "${certs}/ca.crt";
            crlFile = "${certs}/ca.crl";
            certFile = "${certs}/compute-node-0-api.crt";
            keyFile = "${certs}/compute-node-0-api.key";
          };
        };

        virtualisation = virtualisationOptions;

        # Run the L3 network controller on the first computeNode
        services.scl.local-l3-net-ctrl = {
          inherit logLevel;
          enable = true;
          apiHost = "https://${sclApiNode}";
          apiPort = sclApiPort;
          caCertFile = "${certs}/ca.crt";
          crlFile = "${certs}/ca.crl";
          clientCertFile = "${certs}/scl-local-l3-net-ctrl.crt";
          clientKeyFile = "${certs}/scl-local-l3-net-ctrl.key";
          sclBrIpAddress = "192.168.168.1";
          sclBrIpNetmask = "255.255.255.0";
          gatewayDeviceName = "eth0";
        };
      };
    };

  initScript = { nodes, ... }: ''

    ${computeNode0}.start(allow_reboot = True)
    ${managementNode}.start()
    ${managementNode}.wait_for_unit("multi-user.target")

    import json

    # Somehow the IP address of the spawned VMs are not super deterministic, even though they should.
    # Dynamically set a route so the clientNode can reach the VMs spawned by the SCL via the gateway (managed by L3 controller on computeNode0).
    print(${computeNode0}.succeed("ip a s eth1"))
    output = json.loads(${computeNode0}.succeed("ip -j -4 addr show dev eth1"))
    ipv4 = output[0]["addr_info"][0]["local"]
    ${clientNode}.succeed(f"ip route add 192.168.168.0/24 via {ipv4} dev eth1")
  '';
in

{
  sclctlVmLifecycle = {
    name = "sclctl VM lifecycle test";

    inherit nodes;

    testScript = { nodes, ... }: ''
      import time

      ${initScript { inherit nodes; }}

      # Copy CloudInit configuration to clientNode
      ${clientNode}.succeed("""echo "${builtins.readFile ./user-data.yaml}" > ./user-data.yaml""")
      ${clientNode}.succeed("""echo "${builtins.readFile ./vm01-network-config.yaml}" > ./vm01-network-config.yaml""")

      # Register compute nodes.
      ${clientNode}.succeed(
        "sclctl node create compute-node-0 "
        "--nic-api ${netNode0ApiUrl} "
        "--node-api ${computeNode0ApiUrl} "
        "--vcpu 2 --ram 2048"
      )

      # Create separation context.
      ${clientNode}.succeed("sclctl sc create sc01")

      # Create router to enable forwarding of SSH traffic to the VMs.
      ${clientNode}.succeed(
        "sclctl router create sc01 router01 "
        "--external-ip 192.168.168.2 "
        "--internal-ip 192.168.10.1 "
        "--internal-ip-netmask 255.255.255.0 "
        "--forward-tcp 2222:192.168.10.42:22 "
        "--forward-tcp 2223:192.168.10.43:22"
      )

      # Create a VM with 2 vCPU to run on computeNode0.
      ${clientNode}.succeed(
        "sclctl vm create sc01 vm01 "
        "--vcpu 2 --ram 1024 "
        "--boot-volume size=4096,image=http://sclApiNode:9999/ubuntu-22.04-server-cloudimg-amd64.raw "
        "--network-device-name tapvm01 "
        "--cloud-init-user-data user-data.yaml --cloud-init-network-config vm01-network-config.yaml"
      )

      while True:
        output = json.loads(${clientNode}.succeed("sclctl vm show sc01 vm01"))
        if "running" in output['status']:
          break

        print("Waiting for vm01 to be started (volume preparation takes a while) ... " + str(output))
        time.sleep(20)

      # Some debug prints
      output = json.loads(${clientNode}.succeed("sclctl router show sc01 router01"))
      print(str(output))

      CURL_BODY = "curl -s"
      print("Compute API state")
      output = json.loads(${computeNode0}.succeed(f"{CURL_BODY} http://127.0.0.1:${toString computeApiPort}/compute/v1/vms"))
      vm_id = output[0]
      output = json.loads(${computeNode0}.succeed(f"{CURL_BODY} http://127.0.0.1:${toString computeApiPort}/compute/v1/vms/{vm_id}"))
      print(str(output))

      print("ip a output on computeNode0")
      output = ${computeNode0}.succeed("ip a")
      print(output)

      print("ip -netns net-4094 a output on computeNode0")
      output = ${computeNode0}.succeed("ip -netns net-4094 a")
      print(output)

      print("L2 network API state for VLAN 4094:")
      output = json.loads(${computeNode0}.succeed(f"{CURL_BODY} http://127.0.0.1:9000/net/l2/v1/vlans/4094"))
      print(output)

      # Try to access vm01 via SSH.
      ${clientNode}.wait_until_succeeds(
        "sshpass -p 'seven' "
        "ssh -p 2222 seven@192.168.168.2 "
        "-o 'StrictHostKeyChecking no' -o 'UserKnownHostsFile=/dev/null' "
        "-t whoami"
      )

      # Stop vm01
      ${clientNode}.succeed("sclctl vm update sc01 vm01 stopped")

      # Check if the VM is stopped
      while "running" in json.loads(${clientNode}.succeed("sclctl vm show sc01 vm01"))["status"]:
        print("vm01 is still running.")
        time.sleep(1)

      # Start vm01 again
      ${clientNode}.succeed("sclctl vm update sc01 vm01 running")

      while "stopped" in json.loads(${clientNode}.succeed("sclctl vm show sc01 vm01"))["status"]:
        print("vm01 is not running.")
        time.sleep(1)

      # Try to access vm01 via SSH.
      ${clientNode}.wait_until_succeeds(
        "sshpass -p 'seven' "
        "ssh -p 2222 seven@192.168.168.2 "
        "-o 'StrictHostKeyChecking no' -o 'UserKnownHostsFile=/dev/null' "
        "-t whoami"
      )

      # Trigger a reboot of the ComputeNodes to check if the VMs are recovering.
      ${computeNode0}.reboot()
      ${computeNode0}.wait_for_unit("multi-user.target")

      # Try to access vm01 via SSH.
      ${clientNode}.wait_until_succeeds(
        "sshpass -p 'seven' "
        "ssh -p 2222 seven@192.168.168.2 "
        "-o 'StrictHostKeyChecking no' -o 'UserKnownHostsFile=/dev/null' "
        "-t whoami"
      )

      # Delete all resources except nodes.
      ${clientNode}.succeed("sclctl vm delete sc01 vm01")
      ${clientNode}.succeed("sclctl router delete sc01 router01")
      ${clientNode}.succeed("sclctl sc delete sc01")

      # Workaround to check if the sc01 was actually deleted.
      # This command fails until sc01 does not exist anymore.
      ${clientNode}.wait_until_succeeds("sclctl sc create sc01")
    '';
  };

  terraformVmLifecycle = {
    name = "Terraform VM lifecycle test";
    inherit nodes;

    testScript = { nodes, ... }: ''
      ${initScript { inherit nodes; }}

      ${clientNode}.succeed("""echo '${builtins.readFile ./resources.tf}' > ./resource.tf""")

      # Register compute node.
      ${clientNode}.succeed(
        "sclctl node create compute-node-0 "
        "--nic-api ${netNode0ApiUrl} "
        "--node-api ${computeNode0ApiUrl} "
        "--vcpu 2 --ram 2048"
      )

      # Create separation context
      ${clientNode}.succeed("sclctl sc create sc01")

      # Get signed JWT with scid claim for SC "sc01".
      token = ${clientNode}.succeed(
        "curl --silent ${idmApiUrl}/token "
        "-H 'content-type: application/json' "
        "-d '{\"scid\":\"sc01\",\"scope\":\"none\"}'"
      ).strip()

      ${clientNode}.succeed("terraform init -plugin-dir ${pkgs.scl.tf-provider}")
      ${clientNode}.succeed(f"SCL_TF_PROVIDER_BEARER_TOKEN='{token}' terraform apply -var='sc_name=sc01' -auto-approve")

      # Try to access vm01 via SSH.
      ${clientNode}.wait_until_succeeds(
        "sshpass -p 'seven' "
        "ssh -p 2222 seven@192.168.168.2 "
        "-o 'StrictHostKeyChecking no' -o 'UserKnownHostsFile=/dev/null' "
        "-t whoami"
      )

      # Get signed JWT with scid claim for SC "sc01".
      token = ${clientNode}.succeed(
        "curl --silent ${idmApiUrl}/token "
        "-H 'content-type: application/json' "
        "-d '{\"scid\":\"sc01\",\"scope\":\"none\"}'"
      ).strip()

      # Delete all resources created by terraform
      ${clientNode}.succeed(f"SCL_TF_PROVIDER_BEARER_TOKEN='{token}' terraform destroy -auto-approve")

      # Delete the separation context
      ${clientNode}.succeed("sclctl sc delete sc01")

      # Workaround to check if the sc01 was actually deleted.
      # This command fails until sc01 does not exist anymore.
      ${clientNode}.wait_until_succeeds("sclctl sc create sc01")
    '';
  };
}
