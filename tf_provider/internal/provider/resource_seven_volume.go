// SPDX-License-Identifier: GPL-2.0-only
package provider

import (
	"context"

	"github.com/hashicorp/terraform-plugin-sdk/v2/diag"
	"github.com/hashicorp/terraform-plugin-sdk/v2/helper/schema"

	"seven/infrastructure/terraform-provider-seven/internal/client"
)

func resourceVolume() *schema.Resource {
	return &schema.Resource{
		// This description is used by the documentation generator and the language server.
		Description: "VM storage volume",

		CreateContext: resourceVolumeCreate,
		ReadContext:   resourceVolumeRead,
		UpdateContext: resourceVolumeUpdate,
		DeleteContext: resourceVolumeDelete,
		Importer: &schema.ResourceImporter{
			StateContext: schema.ImportStatePassthroughContext,
		},

		Schema: map[string]*schema.Schema{
			"separation_context": {
				Description: "The name of the Separation Context containing this Volume.",
				Type:        schema.TypeString,
				Required:    true,
				ForceNew:    true,
			},
			"name": {
				Description: "Unique, immutable name of the Volume within the Separation Context.",
				Type:        schema.TypeString,
				Required:    true,
				ForceNew:    true,
			},
			"size_mib": {
				Description: "Storage capacity in MiB.",
				Type:        schema.TypeInt,
				Required:    true,
				// TODO: constrain to positive integers
			},
			"url": {
				Description: "URL pointing to initial data of the Volume in raw format. Make sure that size_mib is at least as large as the required disk space.",
				Type:        schema.TypeString,
				Optional:    true,
			},
			"status": {
				Description: "Computed status of the Volume.",
				Type:        schema.TypeString,
				Optional:    true,
				Computed:    true,
				// TODO: limit to set of valid values
			},
			"resource_version": {
				Description: "Resource version used for optimistic concurrency control.",
				Type:        schema.TypeInt,
				Computed:    true,
			},
		},
	}
}

func resourceVolumeCreate(ctx context.Context, d *schema.ResourceData, meta interface{}) diag.Diagnostics {
	// use the meta value to retrieve your client from the provider configure method
	c := meta.(*client.Client)

	// pull data from resource description
	sc := d.Get("separation_context").(string)
	name := d.Get("name").(string)
	size := uint(d.Get("size_mib").(int))
	url := d.Get("url").(string)
	status := d.Get("status").(string)

	// push data to API
	volume, err := c.Volumes(sc).Create(client.Volume{
		Name:              name,
		SeparationContext: sc,
		SizeMiB:           size,
		URL:               url,
		Status:            status,
	})

	if err != nil {
		return diag.FromErr(err)
	}

	d.SetId(makeContextualID(volume.SeparationContext, volume.Name))
	resourceVolumeRead(ctx, d, meta)

	return diag.Diagnostics{}
}

func resourceVolumeRead(ctx context.Context, d *schema.ResourceData, meta interface{}) diag.Diagnostics {
	// use the meta value to retrieve your client from the provider configure method
	c := meta.(*client.Client)

	sc, name, err := parseContextualID(d.Id())
	if err != nil {
		return diag.FromErr(err)
	}

	volume, err := c.Volumes(sc).Get(name)
	if err != nil {
		return diag.FromErr(err)
	}

	// drop ID if volume does not exist anymore
	if volume == nil {
		d.SetId("")
		return diag.Diagnostics{}
	}

	if err := d.Set("separation_context", volume.SeparationContext); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("name", volume.Name); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("size_mib", volume.SizeMiB); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("url", volume.URL); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("status", volume.Status); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("resource_version", volume.ResourceVersion); err != nil {
		return diag.FromErr(err)
	}

	return diag.Diagnostics{}
}

func resourceVolumeUpdate(ctx context.Context, d *schema.ResourceData, meta interface{}) diag.Diagnostics {
	// use the meta value to retrieve your client from the provider configure method
	// client := meta.(*apiClient)

	return diag.Errorf("volume update is not implemented")
}

func resourceVolumeDelete(ctx context.Context, d *schema.ResourceData, meta interface{}) diag.Diagnostics {
	// use the meta value to retrieve your client from the provider configure method
	c := meta.(*client.Client)

	sc, name, err := parseContextualID(d.Id())
	if err != nil {
		return diag.FromErr(err)
	}

	err = c.Volumes(sc).Delete(name)
	if err != nil {
		return diag.FromErr(err)
	}

	return diag.Diagnostics{}
}
