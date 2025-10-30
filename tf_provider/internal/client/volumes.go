// SPDX-License-Identifier: GPL-2.0-only
package client

import (
	"encoding/json"
	"fmt"
	"net/http"
	"strings"
)

////////////////////////////////////////////////////////////////////////////////
// Interfaces for interacting with the volume API.

type VolumesGetter interface {
	Volumes(separationContext string) VolumeInterface
}

type VolumeInterface interface {
	Create(volume Volume) (*Volume, error)
	Update(volume Volume) (*Volume, error)
	Delete(name string) error
	Get(name string) (*Volume, error)
	List() ([]Volume, error)
}

////////////////////////////////////////////////////////////////////////////////
// Implementation of the volume interfaces on top of a `Client` struct.

type volumes struct {
	client *Client
	sc     string
}

func newVolumes(c *Client, sc string) *volumes {
	return &volumes{
		client: c,
		sc:     sc,
	}
}

func (v *volumes) Create(volume Volume) (*Volume, error) {
	rb, err := json.Marshal(volume)
	if err != nil {
		return nil, err
	}

	url := fmt.Sprintf("%s/api/v1/scs/%s/volumes", v.client.BaseURL, v.sc)
	req, err := http.NewRequest("POST", url, strings.NewReader(string(rb)))
	if err != nil {
		return nil, err
	}

	req.Header.Set("Content-Type", "application/json")
	response, err := v.client.doRequest(req)
	if err != nil {
		return nil, err
	}

	if response.Status >= 400 {
		return nil, fmt.Errorf("status: %d, body: %s", response.Status, response.Body)
	}

	newVolume := Volume{}
	err = json.Unmarshal(response.Body, &newVolume)
	if err != nil {
		return nil, err
	}

	return &newVolume, nil
}

func (v *volumes) Update(volume Volume) (*Volume, error) {
	rb, err := json.Marshal(volume)
	if err != nil {
		return nil, err
	}

	url := fmt.Sprintf("%s/api/v1/scs/%s/volumes/%s", v.client.BaseURL, v.sc, volume.Name)
	req, err := http.NewRequest("PUT", url, strings.NewReader(string(rb)))
	if err != nil {
		return nil, err
	}

	req.Header.Set("Content-Type", "application/json")
	response, err := v.client.doRequest(req)
	if err != nil {
		return nil, err
	}

	if response.Status >= 400 {
		return nil, fmt.Errorf("status: %d, body: %s", response.Status, response.Body)
	}

	newVolume := Volume{}
	err = json.Unmarshal(response.Body, &newVolume)
	if err != nil {
		return nil, err
	}

	return &newVolume, nil
}

func (v *volumes) Delete(name string) error {
	url := fmt.Sprintf("%s/api/v1/scs/%s/volumes/%s", v.client.BaseURL, v.sc, name)
	req, err := http.NewRequest("DELETE", url, nil)
	if err != nil {
		return err
	}

	response, err := v.client.doRequest(req)
	if err != nil {
		return err
	}

	// 404 is ok; deleting is successful if the resource doesn't exist after the operation
	if response.Status >= 400 && response.Status != 404 {
		return fmt.Errorf("status: %d, body: %s", response.Status, response.Body)
	}

	return nil
}

func (v *volumes) Get(name string) (*Volume, error) {
	url := fmt.Sprintf("%s/api/v1/scs/%s/volumes/%s", v.client.BaseURL, v.sc, name)
	req, err := http.NewRequest("GET", url, nil)

	if err != nil {
		return nil, err
	}

	response, err := v.client.doRequest(req)
	if err != nil {
		return nil, err
	}

	// "not found" is a valid response; the volume doesn't exist
	if response.Status == 404 {
		return nil, nil
	}

	if response.Status >= 400 {
		return nil, fmt.Errorf("status: %d, body: %s", response.Status, response.Body)
	}

	volume := Volume{}
	err = json.Unmarshal(response.Body, &volume)
	if err != nil {
		return nil, err
	}

	return &volume, nil
}

func (v *volumes) List() ([]Volume, error) {
	url := fmt.Sprintf("%s/api/v1/scs/%s/volumes", v.client.BaseURL, v.sc)
	req, err := http.NewRequest("GET", url, nil)
	if err != nil {
		return nil, err
	}

	response, err := v.client.doRequest(req)
	if err != nil {
		return nil, err
	}

	if response.Status >= 400 {
		return nil, fmt.Errorf("status: %d, body: %s", response.Status, response.Body)
	}

	volumes := []Volume{}
	err = json.Unmarshal(response.Body, &volumes)
	if err != nil {
		return nil, err
	}

	return volumes, nil
}
