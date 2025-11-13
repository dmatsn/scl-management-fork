// SPDX-License-Identifier: GPL-2.0-only
package provider

import (
	"context"
	"encoding/json"
	"errors"

	"github.com/hashicorp/terraform-plugin-sdk/v2/diag"
	"github.com/hashicorp/terraform-plugin-sdk/v2/helper/schema"
	"github.com/hashicorp/terraform-plugin-sdk/v2/helper/validation"

	"seven/infrastructure/terraform-provider-seven/internal/client"
)

func resourceVirtualMachine() *schema.Resource {
	return &schema.Resource{
		// This description is used by the documentation generator and the language server.
		Description: "Virtual machine (SCVM in SCL terminology)",

		CreateContext: resourceVirtualMachineCreate,
		ReadContext:   resourceVirtualMachineRead,
		UpdateContext: resourceVirtualMachineUpdate,
		DeleteContext: resourceVirtualMachineDelete,
		Importer: &schema.ResourceImporter{
			StateContext: schema.ImportStatePassthroughContext,
		},

		Schema: map[string]*schema.Schema{
			"separation_context": {
				Description: "The name of the Separation Context containing this VM.",
				Type:        schema.TypeString,
				Required:    true,
				ForceNew:    true,
			},
			"name": {
				Description: "Unique, immutable name of the VM within the Separation Context.",
				Type:        schema.TypeString,
				Required:    true,
				ForceNew:    true,
			},
			"spec_vcpus": {
				Description: "Amount of virtual CPU cores that must be allocated for the VM.",
				Type:        schema.TypeInt,
				Required:    true,
			},
			"spec_ram_mib": {
				Description: "Amount of RAM in MiB that must be allocated for the VM.",
				Type:        schema.TypeInt,
				Required:    true,
			},
			"spec_boot_volume": {
				Description: "The boot Volume of the VM. Must be an existing Volume ID within the Separation Context.",
				Type:        schema.TypeString,
				Optional:    true,
			},
			"spec_local_boot_volume": {
				Description: "The local boot Volume of the VM.",
				Type:        schema.TypeSet,
				Optional:    true,
				Elem: &schema.Resource{
					Schema: map[string]*schema.Schema{
						"size_mib": {
							Description: "Size of the volume in MebiByte.",
							Type:        schema.TypeInt,
							Required:    true,
						},
						"image": {
							Description: "URL of a remote image for initialising the volume.",
							Type:        schema.TypeString,
							Required:    true,
						},
					},
				},
			},
			"spec_target_state": {
				Description: "The desired target state of the VM.",
				Type:        schema.TypeString,
				Optional:    true,
				Computed:    true,
				ValidateFunc: validation.StringInSlice([]string{
					string(client.VMTargetStatePaused),
					string(client.VMTargetStateRunning),
					string(client.VMTargetStateStopped),
				}, false),
			},
			"spec_network_device_name": {
				Description: "The unique ID of the tap device that should be created for the SC internal networking. Length must be smaller than 16.",
				Type:        schema.TypeString,
				Required:    true,
			},
			"spec_cloud_init_config": {
				Description: "The cloud-init configuration.",
				Type:        schema.TypeString,
				Optional:    true,
			},
			//"status": {},
			"resource_version": {
				Description: "Resource version used for optimistic concurrency control.",
				Type:        schema.TypeInt,
				Computed:    true,
			},
		},
	}
}

func createBootVolumeFromResource(d *schema.ResourceData) (interface{}, error) {
	bootVolume := make(map[string]interface{})

	if bootVolumeName, ok := d.GetOk("spec_boot_volume"); ok {
		bootVolume["volume"] = bootVolumeName.(string)
	} else if localBootVolume, ok := d.GetOk("spec_local_boot_volume"); ok {
		// To read the values the Set needs to be transformed in a map object
		vol := localBootVolume.(*schema.Set).List()[0].(map[string]interface{})
		localVolume := make(map[string]interface{})
		// Read size_mib field
		if size, ok := vol["size_mib"]; ok {
			localVolume["sizeMiB"] = uint(size.(int))
		} else {
			return nil, errors.New("Missing `spec_local_boot_volume.size_mib` field.")
		}
		// Read image field
		if image, ok := vol["image"]; ok {
			localVolume["image"] = image.(string)
		} else {
			return nil, errors.New("Missing `spec_local_boot_volume.image` field.")
		}
		bootVolume["local"] = localVolume
	} else {
		return nil, errors.New("Either `spec_boot_volume` or `spec_local_boot_volume` is required.")
	}

	return bootVolume, nil
}

func resourceVirtualMachineCreate(ctx context.Context, d *schema.ResourceData, meta interface{}) diag.Diagnostics {
	// use the meta value to retrieve your client from the provider configure method
	c := meta.(*client.Client)

	// pull data from resource description
	separationContext := d.Get("separation_context").(string)
	name := d.Get("name").(string)
	vcpus := uint(d.Get("spec_vcpus").(int))
	ram_mib := uint(d.Get("spec_ram_mib").(int))
	networkDeviceName := d.Get("spec_network_device_name").(string)

	bootVolume, err := createBootVolumeFromResource(d)
	if err != nil {
		return diag.FromErr(err)
	}

	var targetState *string
	if val, ok := d.GetOk("spec_target_state"); ok {
		str := val.(string)
		targetState = &str
	} else {
		targetState = nil
	}

	var cloudInitConfig interface{}
	if val, ok := d.GetOk("spec_cloud_init_config"); ok {
		// The field `spec_cloud_init_config` of the `resourceVirtualMachine` schema must be converted from string to a JSON object to conform to the SCL-API data model.
		val_str := val.(string)
		err := json.Unmarshal([]byte(val_str), &cloudInitConfig)
		if err != nil {
			return diag.FromErr(err)
		}
	} else {
		cloudInitConfig = nil
	}

	// push data to API
	vm, err := c.VMs(separationContext).Create(client.VM{
		Name:              name,
		SeparationContext: separationContext,
		Spec: client.VMSpec{
			Resources: client.VMResources{
				VCPU: vcpus,
				RAM:  ram_mib,
			},
			BootVolume:        bootVolume,
			NetworkDeviceName: networkDeviceName,
			CloudInitConfig:   cloudInitConfig,
			TargetState:       targetState,
		},
	})

	if err != nil {
		return diag.FromErr(err)
	}

	d.SetId(makeContextualID(vm.SeparationContext, vm.Name))
	resourceVirtualMachineRead(ctx, d, meta)

	return diag.Diagnostics{}
}

func resourceVirtualMachineRead(ctx context.Context, d *schema.ResourceData, meta interface{}) diag.Diagnostics {
	scName, vmName, err := parseContextualID(d.Id())
	if err != nil {
		return diag.FromErr(err)
	}

	// use the meta value to retrieve your client from the provider configure method
	c := meta.(*client.Client)

	vm, err := c.VMs(scName).Get(vmName)
	if err != nil {
		return diag.FromErr(err)
	}

	// drop ID if VM does not exist anymore
	if vm == nil {
		d.SetId("")
		return diag.Diagnostics{}
	}

	if err := d.Set("separation_context", vm.SeparationContext); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("name", vm.Name); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("spec_vcpus", vm.Spec.Resources.VCPU); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("spec_ram_mib", vm.Spec.Resources.RAM); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("spec_boot_volume", vm.Spec.BootVolume.(map[string]interface{})["volume"]); err != nil {
		return diag.FromErr(err)
	}
	if localVol, ok := vm.Spec.BootVolume.(map[string]interface{})["local"]; ok {
		localBootVolume := make(map[string]interface{})
		if size, ok := localVol.(map[string]interface{})["sizeMib"]; ok {
			localBootVolume["size_mib"] = size.(int)
		}
		if image, ok := localVol.(map[string]interface{})["image"]; ok {
			localBootVolume["image"] = image.(string)
		}
		if err := d.Set("spec_local_boot_volume", []interface{}{localBootVolume}); err != nil {
			return diag.FromErr(err)
		}
	}
	if err := d.Set("spec_network_device_name", vm.Spec.NetworkDeviceName); err != nil {
		return diag.FromErr(err)
	}
	// The JSON field `VM.VmSpec.CloudInitConfig` of the SCL-API model must be converted to a string to match the schema of `resourceVirtualMachine`.
	cloudInitConfig, err := json.Marshal(vm.Spec.CloudInitConfig)
	if err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("spec_cloud_init_config", string(cloudInitConfig)); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("spec_target_state", vm.Spec.TargetState); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("resource_version", vm.ResourceVersion); err != nil {
		return diag.FromErr(err)
	}

	return diag.Diagnostics{}
}

func resourceVirtualMachineUpdate(ctx context.Context, d *schema.ResourceData, meta interface{}) diag.Diagnostics {
	// check target state as a stand-in for _any_ change
	if d.HasChange("spec_target_state") {
		c := meta.(*client.Client)

		sc, _, err := parseContextualID(d.Id())
		if err != nil {
			return diag.FromErr(err)
		}

		// pull data from resource description
		separationContext := d.Get("separation_context").(string)
		name := d.Get("name").(string)
		vcpus := uint(d.Get("spec_vcpus").(int))
		ram_mib := uint(d.Get("spec_ram_mib").(int))
		networkDeviceName := d.Get("spec_network_device_name").(string)
		rv := uint(d.Get("resource_version").(int))

		bootVolume, err := createBootVolumeFromResource(d)
		if err != nil {
			return diag.FromErr(err)
		}

		var targetState *string
		if val, ok := d.GetOk("spec_target_state"); ok {
			str := val.(string)
			targetState = &str
		} else {
			targetState = nil
		}

		var cloudInitConfig interface{}
		if val, ok := d.GetOk("spec_cloud_init_config"); ok {
			// The field `spec_cloud_init_config` of the `resourceVirtualMachine` schema must be converted from string to a JSON object to conform to the SCL-API data model.
			val_str := val.(string)
			err := json.Unmarshal([]byte(val_str), &cloudInitConfig)
			if err != nil {
				return diag.FromErr(err)
			}
		} else {
			cloudInitConfig = nil
		}

		vm := client.VM{
			Name:              name,
			SeparationContext: separationContext,
			Spec: client.VMSpec{
				Resources: client.VMResources{
					VCPU: vcpus,
					RAM:  ram_mib,
				},
				BootVolume:        bootVolume,
				NetworkDeviceName: networkDeviceName,
				CloudInitConfig:   cloudInitConfig,
				TargetState:       targetState,
			},
			ResourceVersion: rv,
		}

		// push data to API
		err = c.VMs(sc).Update(vm)
		if err != nil {
			return diag.FromErr(err)
		}
	}

	return resourceVirtualMachineRead(ctx, d, meta)
}

func resourceVirtualMachineDelete(ctx context.Context, d *schema.ResourceData, meta interface{}) diag.Diagnostics {
	// use the meta value to retrieve your client from the provider configure method
	c := meta.(*client.Client)

	sc, vm, err := parseContextualID(d.Id())
	if err != nil {
		return diag.FromErr(err)
	}

	err = c.VMs(sc).Delete(vm)
	if err != nil {
		return diag.FromErr(err)
	}

	return diag.Diagnostics{}
}
