from delivery import quote_delivery_fee


def receipt_total(subtotal_cents: int, distance_km: int) -> int:
    return subtotal_cents + quote_delivery_fee(distance_km)
