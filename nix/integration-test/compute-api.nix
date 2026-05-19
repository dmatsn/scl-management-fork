# SPDX-License-Identifier: EUPL-1.2
{ pkgs, ... }:

{
  name = "ComputeAPI Test";

  interactive.sshBackdoor.enable = true;

  nodes.computeApi = {
    virtualisation.memorySize = 3072;
    virtualisation.diskSize = 8192;
    virtualisation.graphics = false;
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
    EMPTY_VOLUME_1_UUID = "00000000-0000-1111-0000-000000000001"
    EMPTY_VOLUME_2_UUID = "00000000-0000-1111-0000-000000000002"

    VMM_LOG_DIR = f"/var/log/compute-api/vms/{VM_UUID}"
    VMM_TMP_DIR = f"/var/tmp/compute-api/vms/{VM_UUID}"
    VMM_RUN_DIR = f"/var/run/compute-api/vms/{VM_UUID}"
    VMM_DATA_DIR = f"/var/lib/compute-api/vms/{VM_UUID}"
    VMM_VIRTIOFS_DIR = f"{VMM_DATA_DIR}/virtiofs-share"

    VOLUME_ROOT = "/var/lib/compute-api/volumes";

    BOOT_VOLUME_CONFIG = {
      "local_volume": {
        "remote_image": {
          "size_mib": 4096,
          "url": "http://localhost:9999/ubuntu-22.04-server-cloudimg-amd64.raw",
          "image_type": "raw"
        }
      }
    }

    BOOT_VOLUME_CONFIG_NONSENE_URL = {
      "local_volume": {
        "remote_image": {
          "size_mib": 4096,
          "url": "http://localhost:9999/this-image-does-not-exist.raw",
          "image_type": "qcow2"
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
                "match": { "macaddress": "50:52:54:43:4c:31" },
                "addresses": ["192.168.10.42/24"],
                "gateway4": "192.168.10.1"
              }
            }
          }
        }
      }
    }

    EMPTY_VOLVUME_CONFIG = {
      "local_volume": {
        "empty": 5
      }
    }

    VM_VIRTIOFS_TAG_1 = "test123"
    VM_VIRTIOFS_CONFIG_1 = [ { "host_path": VMM_VIRTIOFS_DIR, "tag": VM_VIRTIOFS_TAG_1 } ]
    VM_VIRTIOFS_TAG_3 = "test321"
    VM_VIRTIOFS_CONFIG_3 = [ { "host_path": VMM_VIRTIOFS_DIR, "readonly": True, "tag": VM_VIRTIOFS_TAG_3, "queue_size": 2048 } ]

    VM_CONFIG = {
      "boot_variant": "cloud_image",
      "vcpu": 2,
      "memory_mb": 1024,
      "block_devices": [
        f"{BOOT_VOLUME_UUID}",
        f"{CLOUDINIT_VOLUME_UUID}",
        f"{EMPTY_VOLUME_1_UUID}"
      ],
      "network_devices": [ { "tap": { "name": "tap01", "mac": "50:52:54:43:4c:31" } }, { "tap": { "name": "loltap" } } ],
      "vsock": True,
      "virtiofs": VM_VIRTIOFS_CONFIG_1,
      "target_state": "running"
    }

    VM_CONFIG_2 = {
      "boot_variant": "cloud_image",
      "vcpu": 1,
      "memory_mb": 1024,
      "block_devices": [
        f"{NONEXISTENT_VOLUME_UUID}",
      ],
      "network_devices": [ { "tap": { "name": "tap01" } } ],
      "target_state": "running"
    }

    VM_CONFIG_3 = {
      "boot_variant": "cloud_image",
      "vcpu": 1,
      "memory_mb": 1000,
      "block_devices": [
        f"{BOOT_VOLUME_UUID}",
        f"{CLOUDINIT_VOLUME_UUID}",
        f"{EMPTY_VOLUME_2_UUID}"
      ],
      "network_devices": [ { "tap": { "name": "tap01", "mac": "50:52:54:43:4c:31" } }, { "tap": { "name": "footap" } } ],
      "vsock": False,
      "virtiofs": VM_VIRTIOFS_CONFIG_3,
      "target_state": "running"
    }

    SSHPASS = (
        "sshpass -p 'seven' "
        "ssh -o 'StrictHostKeyChecking no' -o 'UserKnownHostsFile=/dev/null' -t "
        "seven@192.168.10.42"
    )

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

    # Returns the full path of the CHV socket file of the main VM we use for testing.
    def chv_socket_file():
        sock_files = computeApi.succeed(f"ls {VMM_RUN_DIR}/chv.sock").split()
        assert len(sock_files) == 1
        return sock_files[0]

    def vsock_file():
        vsock_files = computeApi.succeed(f"ls {VMM_RUN_DIR}/ch.vsock").split()
        assert len(vsock_files) == 1
        return vsock_files[0]

    # Similar to CURL_BODY but using the unix domain socket file of the CHV of the main VM we use for testing.
    def curl_chv_body():
        return f"{CURL_BODY} --unix-socket {chv_socket_file()}"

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

    print("Create 2 empty volumes") # We will use these to test the VM update logic.
    status = computeApi.succeed(f"{CURL_STATUS} {POST} http://localhost:4242/compute/v1/volumes?uuid={EMPTY_VOLUME_1_UUID} -d '{json.dumps(EMPTY_VOLVUME_CONFIG)}'")
    assert status == '200'
    status = computeApi.succeed(f"{CURL_STATUS} {POST} http://localhost:4242/compute/v1/volumes?uuid={EMPTY_VOLUME_2_UUID} -d '{json.dumps(EMPTY_VOLVUME_CONFIG)}'")
    assert status == '200'

    print("Updating existing volumes must fail")
    status = computeApi.succeed(f"{CURL_STATUS} {POST} http://localhost:4242/compute/v1/volumes?uuid={CLOUDINIT_VOLUME_UUID} -d '{json.dumps(CLOUDINIT_VOLUME_CONFIG)}'")
    assert int(status) == 403

    print("Four volumes exist")
    vols = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes"))
    assert len(vols) == 4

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
    vol = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes/{EMPTY_VOLUME_1_UUID}"))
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
    pid_file = chv_socket_file()

    print("Check if the vsock socket exists")
    vsock_file = vsock_file()

    print("Main folder structure")
    output = computeApi.succeed("tree -L 10 /var/lib/compute-api/")
    print(output)

    print("Check if the vm services are running")
    systemd_id = VM_UUID.replace("-", "")
    computeApi.succeed(f'systemctl is-active --quiet cloudhypervisor-{systemd_id}')
    computeApi.succeed(f'systemctl is-active --quiet virtiofs-{systemd_id}-{VM_VIRTIOFS_TAG_1}')

    print("Try to ping the VM")
    computeApi.wait_until_succeeds("ping -c 1 192.168.10.42")

    print("Try to access the VM via SSH")
    output = computeApi.wait_until_succeeds(f"{SSHPASS} ip a")
    print("Check guest-side tap device mac address")
    print(output)
    assert "50:52:54:43:4c:31" in output

    print("virtiofs: Verify that the shared directory has been created on the host")
    computeApi.succeed(f"test -d {VMM_VIRTIOFS_DIR}")
    print("virtiofs: Mount the virtiofs device within the VM")
    computeApi.succeed(f"{SSHPASS} sudo mount -t virtiofs {VM_VIRTIOFS_TAG_1} /media")
    print("virtiofs: Create a file from within the VM")
    computeApi.succeed(f"{SSHPASS} sudo touch /media/test")
    print("virtiofs: Check whether the file now also exists on the host")
    computeApi.succeed(f"test -f {VMM_VIRTIOFS_DIR}/test")

    print("Perform a live update of the VM")
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_UUID} -d '{json.dumps(VM_CONFIG_3)}'"
    )
    assert status == '200'

    print("Ssh still works and we can already observe some changes")
    output = computeApi.wait_until_succeeds(f"{SSHPASS} lscpu")
    print(output)

    print("Verify live update changes via CHV API")
    vm_info = computeApi.succeed(f"{curl_chv_body()} {GET} http://localhost/api/v1/vm.info")
    vm_info_json = json.loads(vm_info)
    assert vm_info_json["config"]["cpus"]["boot_vcpus"] == 1, "Wrong vCPUs amount after live update"
    assert vm_info_json["config"]["memory"]["size"] == 1000 * 1024 * 1024, "Wrong RAM amount after live update"
    assert "loltap" not in vm_info, "Tap interface loltap should be detached after live update"
    assert "footap" in vm_info, "Tap interface footap should be attached after live update"
    assert EMPTY_VOLUME_1_UUID not in vm_info, f"{EMPTY_VOLUME_1_UUID} should be detached after live update"
    assert EMPTY_VOLUME_2_UUID in vm_info, f"{EMPTY_VOLUME_2_UUID} should be attached after live update"
    assert vm_info_json["config"]["fs"][0]["tag"] == VM_VIRTIOFS_CONFIG_3[0]["tag"], "Wrong virtiofs tag after live update"
    assert vm_info_json["config"]["fs"][0]["queue_size"] == VM_VIRTIOFS_CONFIG_3[0]["queue_size"], "Wrong virtiofs queue_size after live update"

    print("Verify that vsock is now disabled")
    assert vm_info_json["config"]["vsock"] is None
    computeApi.fail(f"ls {vsock_file}")

    print("Verify volume changes after live update")
    vol = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes/{EMPTY_VOLUME_1_UUID}"))
    assert vol['status']['vm_usage'] == "not_associated", f"Volume {EMPTY_VOLUME_1_UUID} should not be assigned after live update"
    vol = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes/{EMPTY_VOLUME_2_UUID}"))
    assert vol['status']['vm_usage']['used_by_vm'] == f"{VM_UUID}", f"Volume {EMPTY_VOLUME_2_UUID} should be assigned after live update"

    print("Reboot the VM and check if the Guest-VM gets started again")
    computeApi.reboot()

    computeApi.wait_for_unit("multi-user.target")
    computeApi.wait_for_open_port(4242) # ComputeAPI.
    prepare_tap_interface()

    print("The VM status is still running even though the Node was restarted")
    vm = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/vms/{VM_UUID}"))
    assert vm['status'] == 'running'

    print("Access the VM via SSH")
    computeApi.wait_until_succeeds(f"{SSHPASS} whoami")

    print("virtiofs: Mount the virtiofs device within the VM")
    computeApi.succeed(f"{SSHPASS} sudo mount -t virtiofs {VM_VIRTIOFS_TAG_3} /media")
    print("virtiofs: Check if the file in the shared directory exists after reboot")
    computeApi.succeed(f"{SSHPASS} sudo test -f /media/test")
    print("virtiofs: Fail to create a file from within the VM")
    computeApi.fail(f"{SSHPASS} sudo touch /media/fail")

    print("Stop the VM and validate its status")
    status = computeApi.succeed(
      f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_UUID}/stop"
    )
    assert status == '200'
    vm = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/vms/{VM_UUID}"))
    assert vm['status'] == 'stopped'

    prepare_tap_interface()

    print("Update the VM while it is stopped")
    status = computeApi.succeed(f"{CURL_STATUS} {PUT} http://localhost:4242/compute/v1/vms/{VM_UUID} -d '{json.dumps(VM_CONFIG)}'")
    assert status == '200'

    # The update includes a transition from target state stopped to target state running, so the VM should be booting / running.
    print("Verify cold update changes via CHV API")
    vm_info = computeApi.succeed(f"{curl_chv_body()} {GET} http://localhost/api/v1/vm.info")
    vm_info_json = json.loads(vm_info)
    print(vm_info_json)
    assert vm_info_json["state"] == "Running", "VM should be running after update with target state running"
    assert vm_info_json["config"]["cpus"]["boot_vcpus"] == 2, "Wrong vCPUs amount after update"
    assert vm_info_json["config"]["memory"]["size"] == 1024 * 1024 * 1024, "Wrong RAM amount after update"
    assert "footap" not in vm_info, "Tap interface footap should be detached after update"
    assert "loltap" in vm_info, "Tap interface loltap should be attached after update"
    assert EMPTY_VOLUME_2_UUID not in vm_info, f"{EMPTY_VOLUME_2_UUID} should be detached after update"
    assert EMPTY_VOLUME_1_UUID in vm_info, f"{EMPTY_VOLUME_1_UUID} should be attached after update"

    print("Verify volume changes after cold update")
    vol = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes/{EMPTY_VOLUME_2_UUID}"))
    assert vol['status']['vm_usage'] == "not_associated", f"Volume {EMPTY_VOLUME_2_UUID} should not be assigned after live update"
    vol = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes/{EMPTY_VOLUME_1_UUID}"))
    assert vol['status']['vm_usage']['used_by_vm'] == f"{VM_UUID}", f"Volume {EMPTY_VOLUME_1_UUID} should be assigned after live update"


    print("Access the VM via SSH again")
    computeApi.wait_until_succeeds(f"{SSHPASS} whoami")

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
    computeApi.fail(f'systemctl is-active cloudhypervisor-{VM_UUID.replace("-", "")}')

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
    VM_CONFIG_3["target_state"] = "stopped"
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
    status = computeApi.succeed(f"{CURL_STATUS} {DELETE} http://localhost:4242/compute/v1/volumes/{EMPTY_VOLUME_1_UUID}")
    assert status == '200'
    status = computeApi.succeed(f"{CURL_STATUS} {DELETE} http://localhost:4242/compute/v1/volumes/{EMPTY_VOLUME_2_UUID}")
    assert status == '200'

    print("No volume exists anymore")
    vols = json.loads(computeApi.succeed(f"{CURL_BODY} http://127.0.0.1:4242/compute/v1/volumes"))
    assert vols == []

    print("The volumes files are gone")
    computeApi.fail(f"ls {VOLUME_ROOT}/{BOOT_VOLUME_UUID}")
    computeApi.fail(f"ls {VOLUME_ROOT}/{CLOUDINIT_VOLUME_UUID}")
  '';
}
