package main

import (
	"context"
	"database/sql"
	"encoding/json"
	"fmt"
	"time"

	"github.com/heroiclabs/nakama-common/api"
	"github.com/heroiclabs/nakama-common/runtime"
)

// fakestoreCode identifies the fake provider's purchases and subscriptions in
// storage. It lies outside the api.StoreProvider enum (0-4), which the
// registry requires for a runtime provider.
const fakestoreCode = 100

// Error codes for runtime.NewError: gRPC InvalidArgument and Internal.
const (
	codeInvalidArgument = 3
	codeInternal        = 13
)

// fakestore is an IAP provider that trusts its payload, so tests exercise the
// generic purchase and subscription flow without a real store.
type fakestore struct{}

func (fakestore) Name() string                   { return "fakestore" }
func (fakestore) NotificationEndpointId() string { return "fakestore" }
func (fakestore) Code() int                      { return fakestoreCode }

// ValidatePurchase reads transaction_id and product_id, both required.
func (fakestore) ValidatePurchase(ctx context.Context, logger runtime.Logger, db *sql.DB, nk runtime.NakamaModule, payload map[string]any, overrides map[string]any) ([]*runtime.IAPProviderPurchase, error) {
	transactionID, err := requiredString(payload, "transaction_id")
	if err != nil {
		return nil, err
	}
	productID, err := requiredString(payload, "product_id")
	if err != nil {
		return nil, err
	}
	raw, err := json.Marshal(payload)
	if err != nil {
		return nil, runtime.NewError("fakestore: cannot encode the payload", codeInternal)
	}
	return []*runtime.IAPProviderPurchase{{
		TransactionId: transactionID,
		ProductId:     productID,
		PurchaseTime:  time.Now(),
		Environment:   api.StoreEnvironment_SANDBOX,
		RawResponse:   string(raw),
	}}, nil
}

// ValidateSubscription reads original_transaction_id and product_id (both
// required) and expiry_seconds, seconds from now (negative: already expired).
func (fakestore) ValidateSubscription(ctx context.Context, logger runtime.Logger, db *sql.DB, nk runtime.NakamaModule, payload map[string]any, overrides map[string]any) ([]*runtime.IAPProviderSubscription, error) {
	originalID, err := requiredString(payload, "original_transaction_id")
	if err != nil {
		return nil, err
	}
	productID, err := requiredString(payload, "product_id")
	if err != nil {
		return nil, err
	}
	// JSON numbers decode as float64.
	expirySeconds, _ := payload["expiry_seconds"].(float64)
	raw, err := json.Marshal(payload)
	if err != nil {
		return nil, runtime.NewError("fakestore: cannot encode the payload", codeInternal)
	}
	now := time.Now()
	return []*runtime.IAPProviderSubscription{{
		OriginalTransactionId: originalID,
		ProductId:             productID,
		PurchaseTime:          now,
		ExpiryTime:            now.Add(time.Duration(expirySeconds) * time.Second),
		Environment:           api.StoreEnvironment_SANDBOX,
		RawResponse:           string(raw),
	}}, nil
}

// HandleNotification returns no updates.
func (fakestore) HandleNotification(ctx context.Context, logger runtime.Logger, db *sql.DB, nk runtime.NakamaModule, body []byte, headers, query map[string][]string) ([]*runtime.IAPProviderNotification, error) {
	return nil, nil
}

// requiredString returns the non-empty string at key, or an InvalidArgument
// error naming the key.
func requiredString(payload map[string]any, key string) (string, error) {
	value, _ := payload[key].(string)
	if value == "" {
		return "", runtime.NewError("fakestore: "+key+" is required", codeInvalidArgument)
	}
	return value, nil
}

// registerFakestore registers the fake IAP provider with the server.
func registerFakestore(initializer runtime.Initializer) error {
	if err := initializer.RegisterIAPProvider(fakestore{}); err != nil {
		return fmt.Errorf("register iap provider fakestore: %w", err)
	}
	return nil
}
