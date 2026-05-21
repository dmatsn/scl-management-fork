# SPDX-License-Identifier: EUPL-1.2
{ pkgs, lib, ... }:

{
  name = "ComputeAPI Test";

  nodes = {
    computeApi = {
      virtualisation.memorySize = 3072;
      virtualisation.diskSize = 8192;

      services.scl.computeApi = {
        enable = true;
        logLevel = "DEBUG";
      };

      environment.systemPackages = with pkgs; [
        socat
      ];

      systemd.services.image-registry-custom = {
        description = "VM image registry service";
        wantedBy = [ "multi-user.target" ];
        serviceConfig = {
          Restart = "always";
        };
        script = ''
          mkdir -p /tmp/registry
          ${pkgs.python3}/bin/python3 -m http.server -d /tmp/registry 9999
        '';
      };
    };
    # Though this construct seems slightly overcomplicated, this ensures that the image
    # of this test VM is only created in the test run and then discarded, keeping the
    # nix store clean. Additionally, the VM image will only be around 1G in size, instead
    # of multiple GBs.
    testVM = {
      networking = {
        useDHCP = false;
        defaultGateway.address = "192.168.10.1";
        interfaces = {
          eth0 = {
            ipv4 = {
              addresses = [
                {
                  address = "192.168.10.42";
                  prefixLength = 24;
                }
              ];
            };
          };
        };
      };
      services.openssh = {
        enable = true;
        settings = {
          PermitEmptyPasswords = lib.mkDefault true;
          PermitRootLogin = lib.mkDefault "yes";
        };
      };
      security.pam.services.sshd.allowNullPassword = lib.mkDefault true;
      virtualisation = {
        mountHostNixStore = false;
        useNixStoreImage = true;
        diskImage = null;
        useDefaultFilesystems = false;
        fileSystems = lib.mkForce {
          "/" = {
            device = "tmpfs";
            fsType = "tmpfs";
            options = [ "mode=755" ];
          };
          "/nix/store" = {
            device = "/nix/.ro-store";
            fsType = "none";
            options = [ "bind" ];
          };
          "/nix/.ro-store" = {
            device = "/dev/disk/by-label/nix-store";
            fsType = "erofs";
            neededForBoot = true;
            options = [ "ro" ];
          };
        };
      };
      environment.systemPackages = with pkgs; [
        socat
        tmux
      ];
    };
  };

  testScript = { nodes, ... }: ''
    import json
    import time

    # CURL command constants
    CURL_BODY = "curl -s"
    CURL_STATUS = "curl -o /dev/null -s -w '%{http_code}'"
    GET = "-X GET -H 'Content-Type: application/json'"
    PUT = "-X PUT -H 'Content-Type: application/json'"
    POST = "-X POST -H 'Content-Type: application/json'"
    DELETE = "-X DELETE"

    # VM specific constants
    VM_UUID = "00000000-0000-0000-0000-000000000000"
    BOOT_VOLUME_UUID = "00000000-1111-0000-0000-000000000000"

    VMM_LOG_DIR = f"/var/log/compute-api/vms/{VM_UUID}"
    VMM_TMP_DIR = f"/var/tmp/compute-api/vms/{VM_UUID}"
    VMM_RUN_DIR = f"/var/run/compute-api/vms/{VM_UUID}"
    VMM_DATA_DIR = f"/var/lib/compute-api/vms/{VM_UUID}"

    BOOT_VOLUME_CONFIG = {
      "local_volume": {
        "remote_image": {
          "size_mib": 1024,
          "url": "http://localhost:9999/store.img",
          "image_type": "raw"
        }
      }
    }

    VM_CONFIG_DIRECT = {
      "vcpu": 2,
      "memory_mb": 1024,
      "block_devices": [
        f"{BOOT_VOLUME_UUID}",
      ],
      "target_state": "running",
      "vsock": True,
      "network_devices": [ { "tap": { "name": "tap01", "mac": "50:52:54:43:4c:31" } }, { "tap": { "name": "loltap" } } ],
      "boot_variant": {
        "direct_kernel_boot": {
          "kernel": "${nodes.testVM.config.system.build.kernel}/bzImage",
          "initramfs": "${nodes.testVM.config.system.build.initialRamdisk}/${nodes.testVM.config.system.boot.loader.initrdFile}",
          "cmdline": "init=${nodes.testVM.config.system.build.toplevel}/init ${toString nodes.testVM.config.boot.kernelParams} earlyprintk=ttyS0 console=ttyS0"
        }
      }
    }

    # This is only used for checking that updating the boot_variant of an existing VM does not work.
    VM_CONFIG_DIRECT_2 = {
      "vcpu": 2,
      "memory_mb": 1024,
      "block_devices": [
        f"{BOOT_VOLUME_UUID}",
      ],
      "target_state": "running",
      "vsock": True,
      "network_devices": [ { "tap": { "name": "tap01", "mac": "50:52:54:43:4c:31" } }, { "tap": { "name": "loltap" } } ],
      "boot_variant": {
        "direct_kernel_boot": {
          "kernel": "${nodes.computeApi.system.build.kernel}/bzImage",
          "initramfs": "${nodes.computeApi.system.build.initialRamdisk}/${nodes.computeApi.system.boot.loader.initrdFile}",
          "cmdline": "init=${nodes.testVM.system.build.toplevel}/init ${toString nodes.testVM.boot.kernelParams} earlyprintk=ttyS0 console=ttyS0"
        }
      }
    }

    # This checks that ComputeAPI rejects non-existent files for direct kernel boot.
    VM_CONFIG_INCORRECT = {
      "vcpu": 2,
      "memory_mb": 1024,
      "block_devices": [
        f"{BOOT_VOLUME_UUID}",
      ],
      "target_state": "running",
      "network_devices": [ { "tap": { "name": "tap01", "mac": "50:52:54:43:4c:31" } } ],
      "boot_variant": {
        "direct_kernel_boot": {
          "kernel": "/bzImage",
          "initramfs": "${nodes.computeApi.system.build.initialRamdisk}/${nodes.computeApi.system.boot.loader.initrdFile}",
          "cmdline": "init=${nodes.testVM.system.build.toplevel}/init ${toString nodes.testVM.boot.kernelParams} earlyprintk=ttyS0 console=ttyS0"
        }
      }
    }

    def prepare_disk_image():
      # This generates a nix store file to boot from
      testVM.start()
      testVM.wait_for_unit("multi-user.target")
      testVM.crash()
      disk_file = f"{testVM.state_dir}/store.img"
      computeApi.copy_from_host(disk_file, "/tmp/registry/")

    def prepare_tap_interface():
        computeApi.execute("ip tuntap add tap01 mode tap")
        computeApi.execute("ip tuntap add loltap mode tap")
        computeApi.execute("ip tuntap add footap mode tap")
        computeApi.succeed("ip link set tap01 up")
        computeApi.succeed("ip link set loltap up")
        computeApi.succeed("ip link set footap up")
        computeApi.succeed("ip addr add 192.168.10.1/24 dev tap01")
        # Check if the TAP device is up and has a IP address
        computeApi.succeed("ping -c 1 192.168.10.1")

    def vsock_file():
        vsock_files = computeApi.succeed(f"ls {VMM_RUN_DIR}/ch.vsock").split()
        assert len(vsock_files) == 1
        return vsock_files[0]

    computeApi.start(allow_reboot = True)

    print("Wait for required systemd services")
    computeApi.wait_for_unit("multi-user.target")
    computeApi.wait_for_open_port(4242) # ComputeAPI.
    computeApi.wait_for_open_port(9999) # ImageRegistry.

    prepare_disk_image()

    print("No volume exists")
    vols = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes"))
    assert vols == []

    print("Create boot volume")
    status = computeApi.succeed(f"{CURL_STATUS} {POST} http://localhost:4242/compute/v1/volumes?uuid={BOOT_VOLUME_UUID} -d '{json.dumps(BOOT_VOLUME_CONFIG)}'")
    assert status == '200'

    print("Check boot volume")
    status = computeApi.succeed(f"{CURL_STATUS} http://127.0.0.1:4242/compute/v1/volumes/{BOOT_VOLUME_UUID}")
    assert status == '200'

    print("No VM exists")
    vms = json.loads(
      computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/vms")
    )
    assert vms == []

    prepare_tap_interface()

    print("Fail to create a VM with non-existent paths")
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_UUID} -d '{json.dumps(VM_CONFIG_INCORRECT)}'"
    )
    assert status == '400', f"status was {status}"

    print("Create a new VM")
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_UUID} -d '{json.dumps(VM_CONFIG_DIRECT)}'"
    )
    assert status == '200', f"status was {status}"
  
    print("Volumes must be assigned to the VM")
    vol = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes/{BOOT_VOLUME_UUID}"))
    assert vol['status']['vm_usage']['used_by_vm'] == f"{VM_UUID}"

    print("The new VM is in the list of all VMs")
    vms = json.loads(
      computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/vms")
    )
    assert vms == [VM_UUID]

    print("Query the created VM object to validate the object")
    vm = json.loads(
      computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/vms/{VM_UUID}")
    )
    # Check if the VM status is running right after creation.
    assert vm['status'] == 'running'

    print("Starting the running VM works")
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_UUID}/start"
    )
    assert status == '200'

    print("Try to ping the VM")
    computeApi.wait_until_succeeds("ping -c 1 192.168.10.42")

    print("Try to access the VM via SSH")
    output = computeApi.wait_until_succeeds(
      "ssh -o 'StrictHostKeyChecking no' -o 'UserKnownHostsFile=/dev/null' root@192.168.10.42 ip a"
    )
    print("Check guest-side tap device mac address")
    print(output)
    assert "50:52:54:43:4c:31" in output

    print("Fail to update VM's payload (as that is forbidden)")
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_UUID} -d '{json.dumps(VM_CONFIG_DIRECT_2)}'"
    )
    assert status == '400', f"status was {status}"

    vsock_file = vsock_file()

    print("Check if vsock works")
    computeApi.succeed(
      "ssh -o 'StrictHostKeyChecking no' -o 'UserKnownHostsFile=/dev/null' root@192.168.10.42 \"tmux new -d 'socat - VSOCK-LISTEN:1234 &> /tmp/incoming'\""
    )
    # Reduce the probability of a race condition between these processes.
    time.sleep(1)
    computeApi.succeed(
      f"echo -e 'CONNECT 1234\\nHello from host!' | socat - UNIX-CONNECT:{vsock_file}"
    )
    # Reduce the probability of a race condition between these processes.
    time.sleep(1)
    output = computeApi.succeed(
      "ssh -o 'StrictHostKeyChecking no' -o 'UserKnownHostsFile=/dev/null' root@192.168.10.42 cat /tmp/incoming"
    )
    assert "Hello from host!" in output, f"vsock output is {output}!"
  '';
}
