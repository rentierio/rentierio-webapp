from flask import Blueprint, render_template, request, redirect, url_for, flash
from flask_login import login_required, current_user
from app.models import Payment, Apartment, db
from app.payments.forms import AddPaymentForm
from datetime import datetime

payments_bp = Blueprint('payments', __name__)

@payments_bp.route('/payments')
@login_required
def list_payments():
    """Zobrazí seznam všech plateb"""
    if current_user.has_role('admin'):
        payments = Payment.query.all()
    else:
        payments = Payment.query.join(Apartment).filter(Apartment.tenant_id == current_user.id).all()
    
    return render_template('payments/list_payments.html', payments=payments)

@payments_bp.route('/payments/add', methods=['GET', 'POST'])
@login_required
def add_payment():
    """Přidání nové platby k bytu"""
    form = AddPaymentForm()

    if form.validate_on_submit():
        new_payment = Payment(
            apartment_id=form.apartment_id.data,
            amount=form.amount.data,
            date=form.date_paid.data
        )
        db.session.add(new_payment)
        db.session.commit()
        flash('Platba byla úspěšně přidána.', 'success')
        return redirect(url_for('payments.list_payments'))

    return render_template('payments/add_payment.html', form=form)

@payments_bp.route('/payments/mark_paid/<int:payment_id>', methods=['POST'])
@login_required
def mark_paid(payment_id):
    """Označí platbu jako zaplacenou"""
    payment = Payment.query.get_or_404(payment_id)
    payment.is_paid = True
    db.session.commit()
    flash('Platba byla označena jako zaplacená.', 'success')
    return redirect(url_for('payments.list_payments'))

@payments_bp.route('/payments/delete/<int:payment_id>', methods=['POST'])
@login_required
def delete_payment(payment_id):
    """Smazání platby"""
    payment = Payment.query.get_or_404(payment_id)
    db.session.delete(payment)
    db.session.commit()
    flash('Platba byla smazána.', 'success')
    return redirect(url_for('payments.list_payments'))
