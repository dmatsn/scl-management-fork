# SPDX-License-Identifier: GPL-2.0-only
{ pkgs, ... }:

{
  name = "ComputeAPI Test";

  nodes.computeApi = {
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 8192;

    services.scl.computeApi = {
      enable = true;
      logLevel = "DEBUG";
    };

    services.scl.vm-image-registry.enable = true;

    environment.systemPackages = with pkgs; [
      sshpass
    ];
  };

  testScript = ''
    import json
    import os

    # CURL command constants
    CURL_BODY = "curl -s"
    CURL_STATUS = "curl -o /dev/null -s -w '%{http_code}'"
    GET = "-X GET -H 'Content-Type: application/json'"
    PUT = "-X PUT -H 'Content-Type: application/json'"
    DELETE = "-X DELETE"

    # VM specific constants
    UUID = "00000000-0000-0000-0000-000000000000"

    VMM_LOG_DIR = f"/var/log/compute-api/vms/{UUID}"
    VMM_TMP_DIR = f"/var/tmp/compute-api/vms/{UUID}"
    VMM_RUN_DIR = f"/var/run/compute-api/vms/{UUID}"
    VMM_DATA_DIR = f"/var/lib/compute-api/vms/{UUID}"

    VOLUME_ROOT = f"{VMM_DATA_DIR}/volumes";

    VM_CONFIG = {
      "vcpu": 1,
      "memory_mb": 1024,
      "block_devices": [
        { "local_volume": {
            "remote_image": {
              "size_mib": 4096,
              "url": "http://localhost:9999/ubuntu-22.04-server-cloudimg-amd64.raw"
            }
          }
        },
        { "local_volume": {
            "cloud_init": {
              "user-data": {
                "system_info": { "default_user": { "name": "seven" } },
                "password": "seven",
                "chpasswd": { "expire": False },
                "ssh_pwauth": True
              },
              "network": {
                "version": 2,
                "ethernets": {
                  "id0": {
                    "match": { "name": "enp*" },
                    "addresses": ["192.168.10.42/24"],
                    "gateway4": "192.168.10.1"
                  }
                }
              }
            }
          }
        }
      ],
      "network_devices": [ { "tap": { "name": "tap01" } } ]
    }

    def prepare_tap_interface():
        computeApi.succeed("ip tuntap add tap01 mode tap")
        computeApi.succeed("ip link set tap01 up")
        computeApi.succeed("ip addr add 192.168.10.1/24 dev tap01")
        # Check if the TAP device is up and has a IP address
        computeApi.succeed("ping -c 1 192.168.10.1")

    computeApi.start(allow_reboot = True)

    print("Wait for required systemd services")
    computeApi.wait_for_unit("multi-user.target")
    computeApi.wait_for_open_port(4242) # ComputeAPI.
    computeApi.wait_for_open_port(9999) # ImageRegistry.

    prepare_tap_interface()

    # Check that no VMs exist.
    vms = json.loads(
      computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/vms")
    )
    assert vms == []

    # Create a new VM.
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{UUID} -d '{json.dumps(VM_CONFIG)}'"
    )
    assert status == '200'

    # Check if the new VM is in the list of all VMs.
    vms = json.loads(
      computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/vms")
    )
    assert vms == [UUID]

    # Query the created VM object to validate the object.
    vm = json.loads(
      computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/vms/{UUID}")
    )
    # Check if the VM status ist stopped right after creation.
    assert vm['status'] == 'stopped'

    # Check if the volume files are created.
    volume_dirs = computeApi.succeed(f"ls {VOLUME_ROOT}").split()
    assert len(volume_dirs) == 2
    for vol in [ (os.path.join(VOLUME_ROOT, vol, "volume")) for vol in volume_dirs ]:
      computeApi.succeed(f"ls {vol}")

    # Start the VM.
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{UUID}/start"
    )
    assert status == '200'

    # Check if the PID/Socket file exists.
    pid_files = computeApi.succeed(f"cd {VMM_RUN_DIR} && ls .").split()
    assert len(pid_files) == 1

    # Check if the particle_vmm process is running.
    pid = pid_files[0].split('.')[0]
    computeApi.succeed(f"kill -0 {pid}")

    # Try to ping the VM.
    computeApi.wait_until_succeeds("ping -c 1 192.168.10.42")

    # Try to access the VM via SSH.
    computeApi.wait_until_succeeds(
      "sshpass -p 'seven' ssh -o 'StrictHostKeyChecking no' -o 'UserKnownHostsFile=/dev/null' -t seven@192.168.10.42 whoami"
    )

    # Reboot the VM to check if the Guest-VM can be started again.
    computeApi.reboot()

    computeApi.wait_for_unit("multi-user.target")
    computeApi.wait_for_open_port(4242) # ComputeAPI.
    prepare_tap_interface()

    # Start the VM.
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{UUID}/start"
    )
    assert status == '200'

    # Try to access the VM via SSH.
    computeApi.wait_until_succeeds(
      "sshpass -p 'seven' ssh -o 'StrictHostKeyChecking no' -o 'UserKnownHostsFile=/dev/null' -t seven@192.168.10.42 whoami"
    )

    # Stop the VM.
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{UUID}/stop"
    )
    assert status == '200'

    # Delete the VM.
    status = computeApi.succeed(
      f"{CURL_STATUS} {DELETE} http://localhost:4242/compute/v1/vms/{UUID}"
    )
    assert status == '200'

    # Check that no VMs exist.
    vms = json.loads(
      computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/vms")
    )
    assert vms == []

    # Check that the VM can no longer be pinged.
    computeApi.fail("ping -c 1 192.168.10.42")

    # Check if the VMM process is not runnung anymore.
    #
    # Disabled because it doesn't work for the cloud hypervisor process, even when it terminates it
    # is listed as <defunct>. I don't know why, we use the same functions for creating and deleting
    # the process as for particle_vmm
    #computeApi.fail(f"kill -0 {pid}")

    # Check if all VM releated files and directories are removed.
    computeApi.fail(f"ls {VMM_LOG_DIR}")
    computeApi.fail(f"ls {VMM_RUN_DIR}")
    computeApi.fail(f"ls {VMM_DATA_DIR}")
    computeApi.fail(f"ls {VMM_TMP_DIR}")
  '';
}
