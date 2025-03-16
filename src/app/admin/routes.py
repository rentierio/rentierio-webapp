from flask import Blueprint, render_template, request, redirect, url_for, flash
from flask_login import login_required, current_user
from sqlalchemy import func

from app.decorators import admin_required
from app.models import User, Apartment, Payment, db

admin_bp = Blueprint('admin', __name__)


@admin_bp.before_request
def before_request():
    """Kontrola, zda je uživatel přihlášen a má admin práva"""
    if not current_user.is_authenticated:
        flash('Musíte se přihlásit.', 'error')
        return redirect(url_for('auth.login'))
    if not current_user.has_role('admin'):
        flash('Nemáte oprávnění k této stránce.', 'error')
        return redirect(url_for('main.home'))


@admin_bp.route('/dashboard')
@admin_required
def dashboard():
    """Admin dashboard – přehled bytů a uživatelů"""
    users = User.query.all()
    apartments = Apartment.query.all()
    return render_template('admin/dashboard.html', users=users, apartments=apartments)


@admin_bp.route('/users')
@admin_required
def list_users():
    """Seznam uživatelů"""
    users = User.query.all()
    return render_template('admin/list_users.html', users=users)


@admin_bp.route('/users/<int:user_id>')
@admin_required
def user_detail(user_id):
    """Detail uživatele – zobrazí přiřazené byty"""
    user = User.query.get_or_404(user_id)
    apartments = Apartment.query.filter_by(tenant_id=user.id).all()
    return render_template('admin/user_detail.html', user=user, apartments=apartments)


@admin_bp.route('/users/add_role/<int:user_id>', methods=['POST'])
@admin_required
def add_role(user_id):
    """Přidání role uživateli"""
    user = User.query.get_or_404(user_id)
    role = request.form.get('role')
    valid_roles = ['admin', 'tenant']
    if role and role in valid_roles and role not in user.get_roles():
        roles = user.get_roles()
        roles.append(role)
        user.set_roles(roles)
        db.session.commit()
        flash(f'Role {role} přidána uživateli {user.username}.', 'success')
    else:
        flash('Neplatná role nebo již existuje.', 'error')
    return redirect(url_for('admin.list_users'))


@admin_bp.route('/users/remove_role/<int:user_id>', methods=['POST'])
@admin_required
def remove_role(user_id):
    """Odebrání role uživateli"""
    user = User.query.get_or_404(user_id)
    role = request.form.get('role')
    valid_roles = ['admin', 'tenant']
    if role and role in valid_roles and role in user.get_roles():
        roles = user.get_roles()
        roles.remove(role)
        user.set_roles(roles)
        db.session.commit()
        flash(f'Role {role} odebrána uživateli {user.username}.', 'success')
    else:
        flash('Neplatná role nebo uživatel roli nemá.', 'error')
    return redirect(url_for('admin.list_users'))


@admin_bp.route('/users/delete/<int:user_id>', methods=['POST'])
@admin_required
def delete_user(user_id):
    """Smazání uživatele"""
    user = User.query.get_or_404(user_id)
    db.session.delete(user)
    db.session.commit()
    flash(f'Uživatel {user.username} byl smazán.', 'success')
    return redirect(url_for('admin.list_users'))


@admin_bp.route('/apartments')
@admin_required
def list_apartments():
    """Seznam bytových jednotek"""
    apartments = Apartment.query.all()
    return render_template('admin/apartments.html', apartments=apartments)


@admin_bp.route('/apartments/add', methods=['GET', 'POST'])
@admin_required
def add_apartment():
    """Přidání nového bytu"""
    if request.method == 'POST':
        name = request.form.get('name')
        address = request.form.get('address')
        rent_amount = request.form.get('rent_amount')
        due_date = request.form.get('due_date')
        tenant_id = request.form.get('tenant_id')

        new_apartment = Apartment(
            name=name,
            address=address,
            rent_amount=rent_amount,
            due_date=due_date,
            tenant_id=tenant_id
        )
        db.session.add(new_apartment)
        db.session.commit()
        flash('Byt byl úspěšně přidán.', 'success')
        return redirect(url_for('admin.list_apartments'))

    users = User.query.all()
    return render_template('admin/add_apartment.html', users=users)


@admin_bp.route('/apartments/edit/<int:apartment_id>', methods=['GET', 'POST'])
@admin_required
def edit_apartment(apartment_id):
    """Úprava bytu"""
    apartment = Apartment.query.get_or_404(apartment_id)
    if request.method == 'POST':
        apartment.name = request.form.get('name')
        apartment.address = request.form.get('address')
        apartment.rent_amount = request.form.get('rent_amount')
        apartment.due_date = request.form.get('due_date')
        apartment.tenant_id = request.form.get('tenant_id')

        db.session.commit()
        flash('Byt byl úspěšně upraven.', 'success')
        return redirect(url_for('admin.list_apartments'))

    users = User.query.all()
    return render_template('admin/edit_apartment.html', apartment=apartment, users=users)


@admin_bp.route('/apartments/delete/<int:apartment_id>', methods=['POST'])
@admin_required
def delete_apartment(apartment_id):
    """Smazání bytu"""
    apartment = Apartment.query.get_or_404(apartment_id)
    db.session.delete(apartment)
    db.session.commit()
    flash('Byt byl smazán.', 'success')
    return redirect(url_for('admin.list_apartments'))
