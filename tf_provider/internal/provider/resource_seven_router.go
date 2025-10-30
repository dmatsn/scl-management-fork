// SPDX-License-Identifier: GPL-2.0-only
package provider

import (
	"context"

	"github.com/hashicorp/terraform-plugin-sdk/v2/diag"
	"github.com/hashicorp/terraform-plugin-sdk/v2/helper/schema"
	"seven/infrastructure/terraform-provider-seven/internal/client"
)

func resourceSevenRouter() *schema.Resource {
	return &schema.Resource{
		Description: "Network router configuration",

		CreateContext: resourceSevenRouterCreate,
		ReadContext:   resourceSevenRouterRead,
		UpdateContext: resourceSevenRouterUpdate,
		DeleteContext: resourceSevenRouterDelete,
		Importer: &schema.ResourceImporter{
			StateContext: schema.ImportStatePassthroughContext,
		},

		Schema: map[string]*schema.Schema{
			"separation_context": {
				Description: "The name of the Separation Context containing this Router.",
				Type:        schema.TypeString,
				Required:    true,
				ForceNew:    true,
			},
			"name": {
				Description: "Unique, immutable name of the Router within the Separation Context.",
				Type:        schema.TypeString,
				Required:    true,
				ForceNew:    true,
			},
			"external_ip": {
				Description: "External IPv4 address.",
				Type:        schema.TypeString,
				Required:    true,
			},
			"internal_ip": {
				Description: "Internal IPv4 address within the SC internal network.",
				Type:        schema.TypeString,
				Required:    true,
			},
			"internal_ip_netmask": {
				Description: "IPv4 network address mask of the SC internal network.",
				Type:        schema.TypeString,
				Required:    true,
			},
			"forward_tcp_port": {
				Description: "Maps ports associated with the external_ip to a user specified internal dst_ip:dst_port.",
				Type:        schema.TypeList,
				Optional:    true,
				Elem:        resourcePortForwardingRule(),
			},
			"forward_udp_port": {
				Description: "Maps ports associated with the external_ip to a user specified internal dst_ip:dst_port.",
				Type:        schema.TypeList,
				Optional:    true,
				Elem:        resourcePortForwardingRule(),
			},
		},
	}
}

func resourcePortForwardingRule() *schema.Resource {
    return &schema.Resource{
        Description: "Port forwarding rule",
        Schema: map[string]*schema.Schema{
            "src_port": &schema.Schema{
                Type:        schema.TypeInt,
                Description: "The source port associated with the external IP.",
                Required:    true,
            },
            "dst_ip": &schema.Schema{
                Type:        schema.TypeString,
                Description: "The destination IPv4 address to forward traffic to.",
                Required:    true,
            },
            "dst_port": &schema.Schema{
                Type:        schema.TypeInt,
                Description: "The destination port to forward traffic to.",
                Required:    true,
            },
        },
    }
}

func parseForwardingRules(d *schema.ResourceData, key string) []client.Destination {
    var forwardedPorts []client.Destination

    for _, v := range d.Get(key).([]interface{}) {
        var fwd client.Destination
        keyval := v.(map[string]interface{})
        fwd.SrcPort = keyval["src_port"].(int)
        fwd.DstIp = keyval["dst_ip"].(string)
        fwd.DstPort = keyval["dst_port"].(int)
        forwardedPorts = append(forwardedPorts, fwd)
    }

    return forwardedPorts
}

func resourceSevenRouterCreate(ctx context.Context, d *schema.ResourceData, meta interface{}) diag.Diagnostics {
	// Use the meta value to retrieve your client from the provider configure method.
	c := meta.(*client.Client)

	// pull data from resource description
	sc := d.Get("separation_context").(string)
	name := d.Get("name").(string)

	externalIP := d.Get("external_ip").(string)
	internalIP := d.Get("internal_ip").(string)
	internalIPNetmask := d.Get("internal_ip_netmask").(string)
	forwardedTcpPorts := parseForwardingRules(d, "forward_tcp_port")
	forwardedUdpPorts := parseForwardingRules(d, "forward_udp_port")

	// Push data to API.
	router, err := c.Routers(sc).Create(client.Router{
		SeparationContext: sc,
		Name:              name,
		ExternalIP:        externalIP,
		InternalIP:        internalIP,
		InternalIPNetmask: internalIPNetmask,
		ForwardedTcpPorts: forwardedTcpPorts,
		ForwardedUdpPorts: forwardedUdpPorts,
	})

	if err != nil {
		return diag.FromErr(err)
	}

	// TODO: poll/wait until changes are fully processed?

	// it's important that the ID is set before reading
	// data again.
	d.SetId(makeContextualID(router.SeparationContext, router.Name))

	return resourceSevenRouterRead(ctx, d, meta)
}

func resourceSevenRouterRead(ctx context.Context, d *schema.ResourceData, meta interface{}) diag.Diagnostics {
	sc, name, err := parseContextualID(d.Id())
	if err != nil {
		return diag.FromErr(err)
	}

	c := meta.(*client.Client)
	router, err := c.Routers(sc).Get(name)
	if err != nil {
		return diag.FromErr(err)
	}

	// drop ID if volume does not exist anymore
	if router == nil {
		d.SetId("")
		return diag.Diagnostics{}
	}

	if err := d.Set("separation_context", router.SeparationContext); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("name", router.Name); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("external_ip", router.ExternalIP); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("internal_ip", router.InternalIP); err != nil {
		return diag.FromErr(err)
	}
	if err := d.Set("internal_ip_netmask", router.InternalIPNetmask); err != nil {
		return diag.FromErr(err)
	}

	return diag.Diagnostics{}
}

func resourceSevenRouterUpdate(ctx context.Context, d *schema.ResourceData, meta interface{}) diag.Diagnostics {
	sc, _, err := parseContextualID(d.Id())
	if err != nil {
		return diag.FromErr(err)
	}

	c := meta.(*client.Client)

	// pull data from resource description
	dataSC := d.Get("separation_context").(string)
	dataName := d.Get("name").(string)

	externalIP := d.Get("external_ip").(string)
	internalIP := d.Get("internal_ip").(string)
	internalIPNetmask := d.Get("internal_ip_netmask").(string)
	// status must be set to "pending" - should we encode this here
	// by ignoring the config at all?

	// push data to API
	_, err = c.Routers(sc).Update(client.Router{
		SeparationContext: dataSC,
		Name:              dataName,

		ExternalIP:        externalIP,
		InternalIP:        internalIP,
		InternalIPNetmask: internalIPNetmask,
	})

	if err != nil {
		return diag.FromErr(err)
	}

	// TODO: poll/wait until changes are fully processed?

	return resourceSevenRouterRead(ctx, d, meta)
}

func resourceSevenRouterDelete(ctx context.Context, d *schema.ResourceData, meta interface{}) diag.Diagnostics {
	sc, name, err := parseContextualID(d.Id())
	if err != nil {
		return diag.FromErr(err)
	}

	c := meta.(*client.Client)

	err = c.Routers(sc).Delete(name)
	if err != nil {
		return diag.FromErr(err)
	}

	// TODO: poll/wait until changes are fully processed?

	return diag.Diagnostics{}
}
