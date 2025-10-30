This should be a guide on what to keep in mind/check up on when making changes to the provider code. At the moment it is more akin to a bunch of notes that grow as I go.
Many conventions have been adapted from the official tutorials and guidelines and "how the Kubernetes Terraform Provider does things".

This is written against the [Terraform Plugin SDK v2](https://www.terraform.io/plugin/sdkv2/sdkv2-intro), which is the stable and recommended way to write provider plugins for Terraform at the moment (2022-03-29). The [Terraform Plugin Framework](https://www.terraform.io/plugin/framework) is set to replace the SDK at some point, but is in active development right now, which may introduce breaking changes. Terraform's own [decision guide](https://www.terraform.io/plugin/which-sdk) advises against the framework if adapting to breaking changes is too expensive.

# Directory Layout

- a client library for communicating with the infrastructure management API (`internal/client`),
- the provider implementation, including all the resources (`internal/provider/`),
- configuration examples (`examples/`) and generated documentation (`docs/`),
- Miscellaneous meta files.

# Use Case: Add a Field to a Resource Schema

- Modify Terraform resource schema
- Modify Terraform resource methods (create, read, update, delete, import, ...) to serialize, validate and deserialize the property appropriately
- Modify struct in API client

## Modify Terraform Resource Schema

Related official documentation: `https://www.terraform.io/plugin/sdkv2/schemas/schema-behaviors`

- Field names should be _lower_snake_case_ to follow terraform conventions.
- Prefer flattening and prefixing fields from nested structures, e.g. `spec.bootVolume` from JSON data becomes `spec_boot_volume`. Nested structures are possible, and occur occasionally in Kubernetes' Terraform provider, but handling them with the Terraform SDK v2 is a bit convoluted and likely not worth the complexity that would be introduced, just for the sake of matching data structures.
- Set a good `Description` field, I believe this goes into generated docs. (**TODO**: try generating docs and confirm)
- Set an appropriate Type (`schema.TypeBool`, `schema.TypeInt`, `schema.TypeFloat`, `schema.TypeString` or any of the composites)
- Set a `ValidateFunc` if more specific validation is required, e.g. for string patterns, URLs, nonnegative integers. There's a bunch of useful predefined functions in the `github.com/hashicorp/terraform-plugin-sdk/v2/helper/validation` package.
- Set `ForceNew: true` if a change in this field requires deleting and creating a new resource, i.e. it's immutable over the resource's lifetime
- Set either
  - `Required: true` if a value MUST be set,
  - `Optional: true` if a value MAY be set, or
  - `Computed: true` if the value is set automatically by the provider, such as a timestamp or a generated UUID.
  - `Optional` and `Computed` can be used together. (TODO: why, when is this useful/appropriate?)
- Set either one of `Default` or `DefaultFunc` if a default value should be set. The field **must not** be `Required`.

## Modify Terraform Resource Methods

### Parse a Value from Configuration Data

- use `d.Get()` for required values (see Schema)
- use `d.GetOk()` for optional values without a default (see Schema)
- cast into the target type with e.g. `value.(string)`

```go
separationContext := d.Get("separation_context").(string)
```

```go
var targetState *string
if val, ok := d.GetOk("spec_target_state"); ok {
    str := val.(string)
    targetState = &str
} else {
    targetState = nil
}
```

### Write to State

```go
if err := d.Set("spec_network_device_name", vm.Spec.NetworkDeviceName); err != nil {
    return diag.FromErr(err)
}
```

## Modify API schema

API-compliant data structures for API objects are in `client/models.go`

- The struct's field name should be _UpperCamelCase_ to follow Go conventions.
- The JSON field name should be _lowerCamelCase_ to follow API conventions.
- Set `omitempty` in the JSON annotation if the value is optional.
