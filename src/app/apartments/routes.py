from flask import Blueprint, render_template, request, redirect, url_for, flash
from flask_login import login_required, current_user
from app.models import Apartment, db
from app.apartments.forms import ApartmentForm

apartments_bp = Blueprint('apartments', __name__)

@apartments_bp.route('/apartments')
@login_required
def list_apartments():
    """Seznam všech bytů"""
    if current_user.has_role('admin'):
        apartments = Apartment.query.all()
    else:
        apartments = Apartment.query.filter_by(tenant_id=current_user.id).all()
    
    return render_template('apartments/list_apartments.html', apartments=apartments)

@apartments_bp.route('/apartments/add', methods=['GET', 'POST'])
@login_required
def add_apartment():
    """Přidání nového bytu"""
    form = ApartmentForm()

    print("🔍 Načtení stránky nebo odeslání formuláře")  # Ladicí výpis

    if form.validate_on_submit():
        print("✅ Formulář prošel validací:", form.data)  # Ladicí výpis
        
        try:
            new_apartment = Apartment(
                name=form.name.data,
                address=form.address.data,
                rent_amount=form.rent_amount.data,
                due_date=form.due_date.data,
                tenant_id=form.tenant_id.data if current_user.has_role('admin') else current_user.id
            )
            db.session.add(new_apartment)
            db.session.commit()
            print("✅ Byt byl uložen do databáze.")  # Ladicí výpis

            flash('Bytová jednotka byla přidána.', 'success')
            return redirect(url_for('apartments.list_apartments'))
        except Exception as e:
            print("❌ CHYBA při ukládání do databáze:", str(e))  # Ladicí výpis
            db.session.rollback()  # Vrátí změny zpět, pokud nastane chyba
            flash(f'Chyba při přidávání bytu: {str(e)}', 'error')

    else:
        print("❌ Formulář neprošel validací:", form.errors)  # Ladicí výpis

    return render_template('apartments/add_apartment.html', form=form)
