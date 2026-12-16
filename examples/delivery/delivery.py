def quote_delivery_fee(distance_km: int) -> int:
    """Return a delivery quote in cents."""
    return 500 + 80 * distance_km
