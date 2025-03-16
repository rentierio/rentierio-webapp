import json
from .models import Apartment, User, Payment

def json_loads_filter(s):
    """Převede JSON string na Python list/dict"""
    return json.loads(s)

def apartment_name_filter(apartment_id):
    """Vrátí název bytu podle jeho ID"""
    apartment = Apartment.query.get(apartment_id)
    return apartment.name if apartment else 'Neznámý byt'

def user_name_filter(user_id):
    """Vrátí jméno uživatele podle jeho ID"""
    user = User.query.get(user_id)
    return user.username if user else 'Neznámý uživatel'

def unpaid_rent_count(user_id):
    """Vrátí počet nezaplacených nájmů pro daného uživatele"""
    unpaid_count = Payment.query.join(Apartment).filter(
        Apartment.tenant_id == user_id, 
        Payment.is_paid == False
    ).count()
    return unpaid_count

def paid_rent_count(user_id):
    """Vrátí počet zaplacených nájmů pro daného uživatele"""
    paid_count = Payment.query.join(Apartment).filter(
        Apartment.tenant_id == user_id, 
        Payment.is_paid == True
    ).count()
    return paid_count
