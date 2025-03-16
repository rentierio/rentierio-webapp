from flask import Blueprint, render_template
from flask_login import login_required, current_user
from app.models import Apartment, Payment

main_bp = Blueprint('main', __name__)

@main_bp.route('/')
@login_required
def home():
    """Dashboard pro admina i nájemníka"""
    if current_user.has_role('admin'):
        # Admin vidí všechny byty a platby
        apartments = Apartment.query.all()
    else:
        # Nájemník vidí jen svůj byt
        apartments = Apartment.query.filter_by(tenant_id=current_user.id).all()

    return render_template('index.html', apartments=apartments)


@main_bp.route('/profile')
@login_required
def profile():
    """Profilová stránka uživatele s jeho bytem a platbami"""
    user_apartments = Apartment.query.filter_by(tenant_id=current_user.id).all()
    
    payments = Payment.query.join(Apartment).filter(Apartment.tenant_id == current_user.id).all()
    
    return render_template('profile.html', name=current_user.username, apartments=user_apartments, payments=payments)
