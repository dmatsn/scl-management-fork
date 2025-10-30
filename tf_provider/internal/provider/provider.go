// SPDX-License-Identifier: GPL-2.0-only
package provider

import (
	"context"
	"fmt"

	"github.com/hashicorp/terraform-plugin-sdk/v2/diag"
	"github.com/hashicorp/terraform-plugin-sdk/v2/helper/schema"

	"seven/infrastructure/terraform-provider-seven/internal/client"
)

const DEFAULT_API_URL = "https://127.0.0.1:8008"
const ENV_VAR_API_URL = "SCL_TF_PROVIDER_API_URL"
const ENV_VAR_BEARER_TOKEN = "SCL_TF_PROVIDER_BEARER_TOKEN"

func init() {
	// Set descriptions to support markdown syntax, this will be used in document generation
	// and the language server.
	schema.DescriptionKind = schema.StringMarkdown

	// Customize the content of descriptions when output. For example you can add defaults on
	// to the exported descriptions if present.
	// schema.SchemaDescriptionBuilder = func(s *schema.Schema) string {
	// 	desc := s.Description
	// 	if s.Default != nil {
	// 		desc += fmt.Sprintf(" Defaults to `%v`.", s.Default)
	// 	}
	// 	return strings.TrimSpace(desc)
	// }
}

func New(version string) func() *schema.Provider {
	return func() *schema.Provider {
		p := &schema.Provider{
			Schema: map[string]*schema.Schema{
				"bearer_token": {
					Type:        schema.TypeString,
					Description: fmt.Sprintf("Authentication token for API requests. It is recommended to pass this in the environment variable `%s` instead.", ENV_VAR_BEARER_TOKEN),
					DefaultFunc: schema.EnvDefaultFunc(ENV_VAR_BEARER_TOKEN, nil),
					Optional:    true,
					Sensitive:   true,
				},
				"api_url": {
					Type:        schema.TypeString,
					Description: fmt.Sprintf("Base URL for API requests. Can also be set with the environment variable `%s`. Defaults to %s if not set.", ENV_VAR_API_URL, DEFAULT_API_URL),
					DefaultFunc: schema.EnvDefaultFunc(ENV_VAR_API_URL, DEFAULT_API_URL),
					Optional:    true,
				},
			},
			DataSourcesMap: map[string]*schema.Resource{},
			ResourcesMap: map[string]*schema.Resource{
				"seven_virtual_machine": resourceVirtualMachine(),
				"seven_volume":          resourceVolume(),
				"seven_router":          resourceSevenRouter(),
			},
		}

		p.ConfigureContextFunc = configure(version, p)

		return p
	}
}

func configure(version string, p *schema.Provider) func(context.Context, *schema.ResourceData) (interface{}, diag.Diagnostics) {
	return func(ctx context.Context, d *schema.ResourceData) (interface{}, diag.Diagnostics) {
		// Setup a User-Agent for your API client (replace the provider name for yours):
		// userAgent := p.UserAgent("terraform-provider-seven-infrastructure", version)
		// TODO: myClient.UserAgent = userAgent

		var token *string
		if t, ok := d.GetOk("bearer_token"); ok {
			value := t.(string)
			token = &value
		} else {
			token = nil
		}

		api_url := d.Get("api_url").(string)
		client, err := client.New(api_url, token)
		if err != nil {
			return nil, diag.FromErr(err)
		}

		return client, nil
	}
}
