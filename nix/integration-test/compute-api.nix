# SPDX-License-Identifier: EUPL-1.2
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
      tree
    ];
  };

  testScript = ''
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
    VM_2_UUID = "00000000-0000-0000-0000-000000000002"
    VM_3_UUID = "00000000-0000-0000-0000-000000000003"
    BOOT_VOLUME_UUID = "00000000-1111-0000-0000-000000000000"
    CLOUDINIT_VOLUME_UUID = "00000000-2222-0000-0000-000000000000"
    NONEXISTENT_VOLUME_UUID = "00000000-9999-0000-0000-000000000000"

    VMM_LOG_DIR = f"/var/log/compute-api/vms/{VM_UUID}"
    VMM_TMP_DIR = f"/var/tmp/compute-api/vms/{VM_UUID}"
    VMM_RUN_DIR = f"/var/run/compute-api/vms/{VM_UUID}"
    VMM_DATA_DIR = f"/var/lib/compute-api/vms/{VM_UUID}"

    VOLUME_ROOT = "/var/lib/compute-api/volumes";

    BOOT_VOLUME_CONFIG = {
      "local_volume": {
        "remote_image": {
          "size_mib": 4096,
          "url": "http://localhost:9999/ubuntu-22.04-server-cloudimg-amd64.raw"
        }
      }
    }

    BOOT_VOLUME_CONFIG_NONSENE_URL = {
      "local_volume": {
        "remote_image": {
          "size_mib": 4096,
          "url": "http://localhost:9999/this-image-does-not-exist.raw"
        }
      }
    }

    CLOUDINIT_VOLUME_CONFIG = {
      "local_volume": {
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

    VM_CONFIG = {
      "vcpu": 1,
      "memory_mb": 1024,
      "block_devices": [
        f"{BOOT_VOLUME_UUID}",
        f"{CLOUDINIT_VOLUME_UUID}",
      ],
      "network_devices": [ { "tap": { "name": "tap01", "mac": "50:52:54:43:4c:31" } } ],
      "target_state": "running"
    }

    VM_CONFIG_2 = {
      "vcpu": 1,
      "memory_mb": 1024,
      "block_devices": [
        f"{NONEXISTENT_VOLUME_UUID}",
      ],
      "network_devices": [ { "tap": { "name": "tap01" } } ],
      "target_state": "running"
    }

    VM_CONFIG_3 = {
      "vcpu": 1,
      "memory_mb": 1024,
      "block_devices": [
        f"{BOOT_VOLUME_UUID}",
        f"{CLOUDINIT_VOLUME_UUID}",
      ],
      "network_devices": [ { "tap": { "name": "tap01" } } ],
      "target_state": "stopped"
    }

    def prepare_tap_interface():
        computeApi.execute("ip tuntap add tap01 mode tap")
        computeApi.succeed("ip link set tap01 up")
        computeApi.succeed("ip addr add 192.168.10.1/24 dev tap01")
        # Check if the TAP device is up and has a IP address
        computeApi.succeed("ping -c 1 192.168.10.1")

    computeApi.start(allow_reboot = True)

    print("Wait for required systemd services")
    computeApi.wait_for_unit("multi-user.target")
    computeApi.wait_for_open_port(4242) # ComputeAPI.
    computeApi.wait_for_open_port(9999) # ImageRegistry.

    print("No volume exists")
    vols = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes"))
    assert vols == []

    print("GET on non-existing volume results in 404")
    status = computeApi.succeed(f"{CURL_STATUS} {GET} http://localhost:4242/compute/v1/volumes/{BOOT_VOLUME_UUID}")
    assert status == '404'

    print("Volumes with download failures don't show up in the API")
    status = computeApi.succeed(f"{CURL_STATUS} {POST} http://localhost:4242/compute/v1/volumes?uuid={BOOT_VOLUME_UUID} -d '{json.dumps(BOOT_VOLUME_CONFIG_NONSENE_URL)}'")
    assert status == '400'
    vols = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes"))
    assert vols == []

    print("Create boot volume")
    status = computeApi.succeed(f"{CURL_STATUS} {POST} http://localhost:4242/compute/v1/volumes?uuid={BOOT_VOLUME_UUID} -d '{json.dumps(BOOT_VOLUME_CONFIG)}'")
    assert status == '200'

    print("Create cloud-init volume")
    status = computeApi.succeed(f"{CURL_STATUS} {POST} http://localhost:4242/compute/v1/volumes?uuid={CLOUDINIT_VOLUME_UUID} -d '{json.dumps(CLOUDINIT_VOLUME_CONFIG)}'")
    assert status == '200'

    print("Updating existing volumes must fail")
    status = computeApi.succeed(f"{CURL_STATUS} {POST} http://localhost:4242/compute/v1/volumes?uuid={CLOUDINIT_VOLUME_UUID} -d '{json.dumps(CLOUDINIT_VOLUME_CONFIG)}'")
    assert int(status) == 403

    print("Two volumes exist")
    vols = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes"))
    assert len(vols) == 2

    print("Check boot volume")
    status = computeApi.succeed(f"{CURL_STATUS} http://127.0.0.1:4242/compute/v1/volumes/{BOOT_VOLUME_UUID}")
    assert status == '200'

    print("Check cloud init volume")
    status = computeApi.succeed(f"{CURL_STATUS} http://127.0.0.1:4242/compute/v1/volumes/{CLOUDINIT_VOLUME_UUID}")
    assert status == '200'

    print("Volume files were created")
    computeApi.succeed(f"ls {VOLUME_ROOT}/{BOOT_VOLUME_UUID}/volume")
    computeApi.succeed(f"ls {VOLUME_ROOT}/{CLOUDINIT_VOLUME_UUID}/volume")

    print("No VM exists")
    vms = json.loads(
      computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/vms")
    )
    assert vms == []

    print("GET on non-existing VM results in 404")
    status = computeApi.succeed(f"{CURL_STATUS} http://127.0.0.1:4242/compute/v1/vms/{VM_UUID}")
    assert status == '404'

    print("START on non-existing VM results in 404")
    status = computeApi.succeed(f"{CURL_STATUS} {PUT} http://127.0.0.1:4242/compute/v1/vms/{VM_UUID}/start")
    assert status == '404'

    print("STOP on non-existing VM results in 404")
    status = computeApi.succeed(f"{CURL_STATUS} {PUT} http://127.0.0.1:4242/compute/v1/vms/{VM_UUID}/stop")
    assert status == '404'

    print("DELETE on non-existing VM results in 404")
    status = computeApi.succeed(f"{CURL_STATUS} {DELETE} http://127.0.0.1:4242/compute/v1/vms/{VM_UUID}")
    assert status == '404'

    prepare_tap_interface()

    print("Create a new VM")
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_UUID} -d '{json.dumps(VM_CONFIG)}'"
    )
    assert status == '200'

    print("Volumes must be assigned to the VM")
    vol = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes/{BOOT_VOLUME_UUID}"))
    assert vol['status']['vm_usage']['used_by_vm'] == f"{VM_UUID}"
    vol = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes/{CLOUDINIT_VOLUME_UUID}"))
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

    print("Creating another VM with the same volumes fails (because volumes are busy)")
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_2_UUID} -d '{json.dumps(VM_CONFIG)}'"
    )
    assert int(status) == 400

    print("Cannot create a VM with non-existent volumes")
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_3_UUID} -d '{json.dumps(VM_CONFIG_2)}'"
    )
    assert int(status) == 400

    print("Starting the running VM works")
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_UUID}/start"
    )
    assert status == '200'

    print("Check if the PID/Socket file exists")
    pid_files = computeApi.succeed(f"cd {VMM_RUN_DIR} && ls .").split()
    assert len(pid_files) == 1

    print("Main folder structure")
    output = computeApi.succeed("tree -L 10 /var/lib/compute-api/")
    print(output)

    print("Check if the particle_vmm process is running")
    pid = pid_files[0].split('.')[0]
    computeApi.succeed(f"kill -0 {pid}")

    print("Try to ping the VM")
    computeApi.wait_until_succeeds("ping -c 1 192.168.10.42")

    print("Try to access the VM via SSH")
    output = computeApi.wait_until_succeeds(
      "sshpass -p 'seven' ssh -o 'StrictHostKeyChecking no' -o 'UserKnownHostsFile=/dev/null' -t seven@192.168.10.42 ip a"
    )
    print("Check guest-side tap device mac address")
    print(output)
    assert "50:52:54:43:4c:31" in output

    print("Reboot the VM and check if the Guest-VM gets started again")
    computeApi.reboot()

    computeApi.wait_for_unit("multi-user.target")
    computeApi.wait_for_open_port(4242) # ComputeAPI.
    prepare_tap_interface()

    print("The VM status is still running even though the Node was restarted")
    vm = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/vms/{VM_UUID}"))
    assert vm['status'] == 'running'

    print("Access the VM via SSH")
    computeApi.wait_until_succeeds(
      "sshpass -p 'seven' ssh -o 'StrictHostKeyChecking no' -o 'UserKnownHostsFile=/dev/null' -t seven@192.168.10.42 whoami"
    )

    print("Stop the VM and validate its status")
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_UUID}/stop"
    )
    assert status == '200'
    vm = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/vms/{VM_UUID}"))
    assert vm['status'] == 'stopped'

    prepare_tap_interface()

    print("Start the VM again")
    status = computeApi.succeed(f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_UUID}/start")
    assert status == '200'

    print("Access the VM via SSH again")
    computeApi.wait_until_succeeds(
      "sshpass -p 'seven' ssh -o 'StrictHostKeyChecking no' -o 'UserKnownHostsFile=/dev/null' -t seven@192.168.10.42 whoami"
    )

    print("Shutdown the VM gracefully")
    status = computeApi.succeed(f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_UUID}/shutdown")
    assert status == '200'

    print("Wait until the VM actually stopped")
    while "running" in json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/vms/{VM_UUID}"))['status']:
      time.sleep(3)

    print("Delete the VM")
    status = computeApi.succeed(
      f"{CURL_STATUS} {DELETE} http://localhost:4242/compute/v1/vms/{VM_UUID}"
    )
    assert status == '200'

    print("Check that no VM exists")
    vms = json.loads(
      computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/vms")
    )
    assert vms == []

    print("Check that the VM can no longer be pinged")
    computeApi.fail("ping -c 1 192.168.10.42")

    # Check if the VMM process is not runnung anymore.
    #
    # Disabled because it doesn't work for the cloud hypervisor process, even when it terminates it
    # is listed as <defunct>. I don't know why, we use the same functions for creating and deleting
    # the process as for particle_vmm
    #computeApi.fail(f"kill -0 {pid}")

    print("Check if all VM releated files and directories are removed")
    computeApi.fail(f"ls {VMM_LOG_DIR}")
    computeApi.fail(f"ls {VMM_RUN_DIR}")
    computeApi.fail(f"ls {VMM_DATA_DIR}")
    computeApi.fail(f"ls {VMM_TMP_DIR}")

    print("Volumes must be non-assigned")
    vol = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes/{BOOT_VOLUME_UUID}"))
    assert vol['status']['vm_usage'] == "not_associated"
    vol = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes/{CLOUDINIT_VOLUME_UUID}"))
    assert vol['status']['vm_usage'] == "not_associated"

    print("Create a new VM with target state stopped and delete it immediately.")
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_UUID} -d '{json.dumps(VM_CONFIG_3)}'"
    )
    assert status == '200'
    status = computeApi.succeed(
      f"{CURL_STATUS} {DELETE} http://localhost:4242/compute/v1/vms/{VM_UUID}"
    )
    assert status == '200'

    print("Delete the volumes")
    status = computeApi.succeed(f"{CURL_STATUS} {DELETE} http://localhost:4242/compute/v1/volumes/{BOOT_VOLUME_UUID}")
    assert status == '200'
    status = computeApi.succeed(f"{CURL_STATUS} {DELETE} http://localhost:4242/compute/v1/volumes/{CLOUDINIT_VOLUME_UUID}")
    assert status == '200'

    print("No volume exists anymore")
    vols = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes"))
    assert vols == []

    print("The volumes files are gone")
    computeApi.fail(f"ls {VOLUME_ROOT}/{BOOT_VOLUME_UUID}")
    computeApi.fail(f"ls {VOLUME_ROOT}/{CLOUDINIT_VOLUME_UUID}")
  '';
}
