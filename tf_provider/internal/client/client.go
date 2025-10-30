// SPDX-License-Identifier: GPL-2.0-only
package client

import (
	"io/ioutil"
	"net/http"
	"time"
)

type Client struct {
	BaseURL    string
	HTTPClient *http.Client
	Token      *string
}

func New(baseURL string, token *string) (*Client, error) {
	c := Client{
		HTTPClient: &http.Client{Timeout: 10 * time.Second},
		Token:      token,
		BaseURL:    baseURL,
	}

	return &c, nil
}

type Response struct {
	Status int
	Body   []byte
}

// Send a generic HTTP request and wait for the response.
func (c *Client) doRequest(req *http.Request) (*Response, error) {
	// send authorization token if the client has one
	if c.Token != nil {
		req.Header.Set("Authorization", "Bearer "+*c.Token)
	}

	res, err := c.HTTPClient.Do(req)
	if err != nil {
		return nil, err
	}
	defer res.Body.Close()

	body, err := ioutil.ReadAll(res.Body)
	if err != nil {
		return nil, err
	}

	return &Response{Status: res.StatusCode, Body: body}, err
}

////////////////////////////////////////////////////////////////////////////////
// Implement *Getter interfaces for all the API objects on top of `Client`.

func (c *Client) Routers(separationContext string) RouterInterface {
	return newRouters(c, separationContext)
}

func (c *Client) VMs(separationContext string) VMInterface {
	return newVMs(c, separationContext)
}

func (c *Client) Volumes(separationContext string) VolumeInterface {
	return newVolumes(c, separationContext)
}
