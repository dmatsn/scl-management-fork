// SPDX-License-Identifier: GPL-2.0-only
package client

// - Seven Separation Context
type SeparationContext struct {
	Name            string `json:"name"`
	ResourceVersion uint   `json:"resourceVersion,omitempty"`

	VlanTag uint `json:"vlanTag,omitempty"`
}

type VM struct {
	SeparationContext string `json:"separationContext"`
	Name              string `json:"name"`
	ResourceVersion   uint   `json:"resourceVersion,omitempty"`

	Spec VMSpec `json:"spec"`
}

type VMSpec struct {
	Resources         VMResources `json:"resources"`
	BootVolume        interface{} `json:"bootVolume"`
	NetworkDeviceName string      `json:"networkDeviceName"`
	CloudInitConfig   interface{} `json:"cloudInitConfig,omitempty"`
	TargetState       *string     `json:"targetState,omitempty"`
}

type VMResources struct {
	RAM  uint `json:"ramMiB"`
	VCPU uint `json:"vcpu"`
}

type VMTargetState string

// valid VM target states
const (
	VMTargetStateRunning VMTargetState = "running"
	VMTargetStatePaused  VMTargetState = "paused"
	VMTargetStateStopped VMTargetState = "stopped"
)

var TargetStates = []VMTargetState{
	VMTargetStateRunning,
	VMTargetStatePaused,
	VMTargetStateStopped,
}

type Volume struct {
	SeparationContext string `json:"separationContext"`
	Name              string `json:"name"`
	ResourceVersion   uint   `json:"resourceVersion,omitempty"`

	SizeMiB uint   `json:"sizeMiB"`
	URL     string `json:"url,omitempty"`
	Status  string `json:"status,omitempty"`
}

type Router struct {
	SeparationContext string `json:"separationContext"`
	Name              string `json:"name"`
	ResourceVersion   uint   `json:"resourceVersion,omitempty"`

	ExternalIP        string        `json:"externalIp"`
	InternalIP        string        `json:"internalIp"`
	InternalIPNetmask string        `json:"internalIpNetmask"`
	ForwardedTcpPorts []Destination `json:"forwardedTcpPorts"`
	ForwardedUdpPorts []Destination `json:"forwardedUdpPorts"`
}

type Destination struct {
	SrcPort int    `json:"srcPort"`
	DstIp   string `json:"dstIp"`
	DstPort int    `json:"dstPort"`
}

type RouterStatus string

// valid router statuses
const (
	RouterStatusPending RouterStatus = "pending"
	RouterStatusActive  RouterStatus = "active"
)
